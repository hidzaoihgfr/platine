//! Parler à un hébergeur de fichiers compatible « S3 » : ranger un fichier, le reprendre, l'effacer.
//! Chaque demande porte sa signature dans son adresse. L'iPhone fait les mêmes calculs : `iphone/Sources/Modele/Signed.swift`.
use crate::{proof, Error};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::{
    io::Read,
    sync::atomic::{AtomicI64, Ordering::Relaxed},
    time::Duration,
};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Key {
    pub id: String,
    pub secret: String,
}

/// Où sont rangés les fichiers.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Place {
    /// « https://s3.eu-central-003.backblazeb2.com »
    pub url: String,
    pub region: String,
    pub bucket: String,
}

/// Pourquoi l'hébergeur n'a pas fait ce qu'on lui demandait.
#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    /// Pas d'internet, ou un hébergeur débordé : cela passera.
    Away,
    /// La clé ne marche pas, ou ne marche plus.
    Refused,
    /// Plus de place, ou la limite gratuite du jour est atteinte.
    Full,
    Gone,
    /// On s'est arrêté exprès.
    Stopped,
    Other(String),
}

impl Trouble {
    pub fn phrase(&self) -> String {
        match self {
            Self::Away => "Backblaze ne répond pas. Vérifie internet : l'envoi reprendra tout seul.".into(),
            Self::Refused => "Backblaze refuse cette clé. Crées-en une nouvelle, puis relie-le à nouveau.".into(),
            Self::Full => "Backblaze a atteint sa limite gratuite. L'envoi reprendra tout seul demain.".into(),
            Self::Gone => "Un fichier a disparu de chez Backblaze.".into(),
            Self::Stopped => "L'envoi est arrêté.".into(),
            Self::Other(why) => format!("Backblaze a répondu quelque chose d'inattendu : {why}"),
        }
    }
}
impl From<Trouble> for Error {
    fn from(t: Trouble) -> Self {
        Error(t.phrase())
    }
}

/// De combien de secondes la montre de l'hébergeur avance sur celle de ce PC : une signature mal datée serait refusée.
static LATE: AtomicI64 = AtomicI64::new(0);

/// Lit l'heure dans une réponse, et rend la réponse.
pub fn answer(r: Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, Trouble> {
    let clock = |r: &ureq::Response| {
        if let Some(t) = r.header("Date").and_then(|d| httpdate::parse_http_date(d).ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
            LATE.store(t.as_secs() as i64 - crate::now() / 1000, Relaxed);
        }
    };
    match r {
        Ok(r) => {
            clock(&r);
            Ok(r)
        }
        Err(ureq::Error::Transport(_)) => Err(Trouble::Away),
        Err(ureq::Error::Status(code, r)) => {
            clock(&r);
            let mut text = String::new();
            let _ = r.into_reader().take(20_000).read_to_string(&mut text);
            Err(match code {
                401 | 403 if text.contains("cap exceeded") || text.contains("cap_exceeded") => Trouble::Full,
                401 | 403 => Trouble::Refused,
                404 => Trouble::Gone,
                408 | 429 | 500..=599 => Trouble::Away,
                _ => Trouble::Other(format!("{code} {}", tag(&text, "Code").map_or_else(|| text.chars().take(160).collect(), String::from))),
            })
        }
    }
}

/// `url` : là où l'on va. Le mandataire d'une entreprise ne sert que pour sortir sur internet.
pub fn agent(url: &str) -> ureq::Agent {
    let b = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).timeout_write(Duration::from_secs(60)).user_agent("Platine").try_proxy_from_env(url.starts_with("https:"));
    // Le chiffrement de Windows : il connaît aussi les antivirus qui s'intercalent.
    #[cfg(windows)]
    let b = match native_tls::TlsConnector::new() {
        Ok(t) => b.tls_connector(std::sync::Arc::new(t)),
        Err(_) => b,
    };
    b.build()
}

fn mac(key: &[u8], text: &str) -> Vec<u8> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).expect("toute longueur convient");
    m.update(text.as_bytes());
    m.finalize().into_bytes().to_vec()
}

/// « 20130524 » et « 20130524T000000Z ».
fn stamp(at: i64) -> (String, String) {
    let (days, s) = (at.div_euclid(86_400), at.rem_euclid(86_400));
    // Du nombre de jours depuis 1970 à la date, sans passer par un calendrier.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let day = format!("{:04}{m:02}{d:02}", yoe + era * 400 + i64::from(m <= 2));
    let time = format!("{day}T{:02}{:02}{:02}Z", s / 3600, s / 60 % 60, s % 60);
    (day, time)
}

fn escape(s: &str, slash: bool) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) || (b == b'/' && slash) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Une adresse signée : elle suffit, seule, pour faire cette demande-là, pendant `lasts` secondes.
#[allow(clippy::too_many_arguments)]
pub fn sign(method: &str, base: &str, path: &str, query: &[(&str, &str)], region: &str, key: &Key, at: i64, lasts: u32) -> String {
    let (day, time) = stamp(at);
    let scope = format!("{day}/{region}/s3/aws4_request");
    let (who, lasts) = (format!("{}/{scope}", key.id), lasts.to_string());
    let common = [("X-Amz-Algorithm", "AWS4-HMAC-SHA256"), ("X-Amz-Credential", &who), ("X-Amz-Date", &time), ("X-Amz-Expires", &lasts), ("X-Amz-SignedHeaders", "host")];
    let mut all: Vec<(String, String)> = query.iter().chain(&common).map(|(k, v)| (escape(k, false), escape(v, false))).collect();
    all.sort();
    let query = all.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
    let path = escape(path, true);
    let host = base.split("://").last().unwrap_or(base);
    let asked = format!("{method}\n{path}\n{query}\nhost:{host}\n\nhost\nUNSIGNED-PAYLOAD");
    let text = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{}", proof::digest(asked.as_bytes()));
    let k = [day.as_str(), region, "s3", "aws4_request"].iter().fold(format!("AWS4{}", key.secret).into_bytes(), |k, part| mac(&k, part));
    format!("{base}{path}?{query}&X-Amz-Signature={}", proof::hex(&mac(&k, &text)))
}

/// Ce qu'il y a entre `<nom>` et `</nom>`.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let from = text.find(&format!("<{name}>"))? + name.len() + 2;
    Some(&text[from..from + text[from..].find(&format!("</{name}>"))?])
}

/// Un fichier chez l'hébergeur. Une version plus récente peut le cacher : il prend quand même de la place.
#[derive(Debug, PartialEq)]
pub struct Stored {
    pub name: String,
    pub version: String,
    pub size: u64,
    pub latest: bool,
}

pub struct Space {
    pub agent: ureq::Agent,
    pub place: Place,
    pub key: Key,
}

impl Space {
    /// Une demande signée, à l'heure de l'hébergeur.
    fn ask(&self, method: &str, name: &str, query: &[(&str, &str)], send: impl FnOnce(ureq::Request) -> Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, Trouble> {
        let (p, late) = (&self.place, LATE.load(Relaxed));
        let url = sign(method, &p.url, &format!("/{}{}{name}", p.bucket, if name.is_empty() { "" } else { "/" }), query, &p.region, &self.key, crate::now() / 1000 + late, 3600);
        match answer(send(self.agent.request(method, &url))) {
            // La montre de ce PC était fausse, la signature aussi. La réponse a donné l'heure : la prochaine sera bonne.
            Err(Trouble::Refused) if LATE.load(Relaxed).abs_diff(late) > 300 => Err(Trouble::Away),
            r => r,
        }
    }

    /// Range un fichier, et rend le numéro de sa version.
    pub fn put(&self, name: &str, kind: &str, size: u64, body: impl Read) -> Result<String, Trouble> {
        let r = self.ask("PUT", name, &[], |r| r.set("Content-Type", kind).set("Content-Length", &size.to_string()).send(body))?;
        Ok(r.header("x-amz-version-id").unwrap_or_default().to_string())
    }

    /// Efface pour de bon, sans attendre le ménage de l'hébergeur : la place est rendue aussitôt.
    pub fn delete(&self, name: &str, version: &str) -> Result<(), Trouble> {
        let which: &[_] = if version.is_empty() { &[] } else { &[("versionId", version)] };
        match self.ask("DELETE", name, which, ureq::Request::call) {
            Ok(_) | Err(Trouble::Gone) => Ok(()),
            Err(t) => Err(t),
        }
    }

    /// Tout ce qui est rangé là.
    pub fn list(&self) -> Result<Vec<Stored>, Trouble> {
        let mut out = vec![];
        let mut after: Option<(String, String)> = None;
        loop {
            let mut query = vec![("versions", ""), ("max-keys", "1000")];
            if let Some((k, v)) = &after {
                query.extend([("key-marker", k.as_str()), ("version-id-marker", v.as_str())]);
            }
            let text = self.ask("GET", "", &query, ureq::Request::call)?.into_string().map_err(|_| Trouble::Away)?;
            for part in text.split("<Version>").skip(1) {
                let get = |n| tag(part, n).unwrap_or_default().to_string();
                out.push(Stored { name: get("Key"), version: get("VersionId"), size: get("Size").parse().unwrap_or(0), latest: get("IsLatest") == "true" });
            }
            match (tag(&text, "IsTruncated"), tag(&text, "NextKeyMarker")) {
                (Some("true"), Some(k)) => after = Some((k.into(), tag(&text, "NextVersionIdMarker").unwrap_or_default().into())),
                _ => return Ok(out),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'exemple publié par Amazon, qui a inventé cette façon de signer. L'iPhone vérifie le même.
    #[test]
    fn signs_like_the_published_example() {
        let key = Key { id: "AKIAIOSFODNN7EXAMPLE".into(), secret: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into() };
        let url = sign("GET", "https://examplebucket.s3.amazonaws.com", "/test.txt", &[], "us-east-1", &key, 1_369_353_600, 86_400);
        assert_eq!(
            url,
            "https://examplebucket.s3.amazonaws.com/test.txt?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20130524%2Fus-east-1%2Fs3%2Faws4_request&X-Amz-Date=20130524T000000Z&X-Amz-Expires=86400&X-Amz-SignedHeaders=host&X-Amz-Signature=aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404"
        );
    }

    /// Les mêmes demandes, signées par l'outil officiel d'Amazon.
    #[test]
    fn signs_like_the_official_tool() {
        let key = Key { id: "0035a1b2c3d4e5f0000000001".into(), secret: "K003secret+/=x".into() };
        type Case = (&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)], u32, &'static str);
        let cases: [Case; 4] = [
            ("GET", "https://s3.eu-central-003.backblazeb2.com", "/platine-0011223344556677/morceaux/12-1a2b3c4d.mp3", &[], 93600, "43b48c08cac94145767b28015252da98d11df123f396c97043b2cd5a492cd03c"),
            ("PUT", "http://127.0.0.1:4950", "/platine-aa/bibliotheque", &[], 3600, "81fdfedaa80a4f3e66d7eabcc6684f0ec5c0d64c4ff58ac9b38178254b6d7af4"),
            ("DELETE", "https://s3.eu-central-003.backblazeb2.com", "/platine-aa/pochettes/abc-p.jpg", &[("versionId", "4_z27c88f1d182b150646ff0b16_f1004ba650fe24e6b_d20270101_m012853_c003_v0312000_t0049")], 3600, "8c1fb2e9167ebcc04e0dafc3070ca9746352c27da3a50fde06513e8159c97a33"),
            ("GET", "https://s3.eu-central-003.backblazeb2.com", "/platine-aa", &[("versions", ""), ("max-keys", "1000"), ("key-marker", "morceaux/é 1+2&3.mp3"), ("version-id-marker", "a/b=c")], 60, "9a7c7ddff32c323326b3562ba00bfb5fd6e1962e345074f49accf42cc1a037dd"),
        ];
        for (method, base, path, query, lasts, expected) in cases {
            let url = sign(method, base, path, query, "eu-central-003", &key, 1798859045, lasts);
            assert!(url.ends_with(&format!("&X-Amz-Signature={expected}")), "{method} {path} : {url}");
        }
    }

    #[test]
    fn dates() {
        for (at, day) in [(0, "19700101T000000Z"), (951_782_399, "20000228T235959Z"), (951_782_400, "20000229T000000Z"), (1_798_761_600, "20270101T000000Z"), (4_107_542_400, "21000301T000000Z")] {
            assert_eq!(stamp(at).1, day);
        }
    }

    #[test]
    fn reads_answers() {
        let text = "<A><Key>un</Key><Size>12</Size></A>";
        assert_eq!((tag(text, "Key"), tag(text, "Size"), tag(text, "Rien")), (Some("un"), Some("12"), None));
    }
}
