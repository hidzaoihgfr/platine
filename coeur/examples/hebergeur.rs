//! Un faux Backblaze, pour les essais : les mêmes demandes, les mêmes réponses, les mêmes refus. Il refait chaque signature de son côté.
//! Il ne fait pas partie de l'application.
//! Usage : hebergeur <port>. La clé à donner à Platine est « 0035a1b2c3d4e5f0000000001 », avec le secret « K003essaiEssaiEssaiEssaiEssaiEs ».
//! Avec FICHIERS=<adresse>,<clé>,<secret>, un vrai serveur « S3 » range les fichiers à sa place (MinIO, par exemple) : un juge de plus.
//! Pendant qu'il tourne : POST /essai/panne, /plein, /lent/<millisecondes>, /oublie (les clés créées par Platine), /normal, ou /etat.
#![allow(dead_code)]
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tiny_http::{Header, Method, Request, Response, Server};

pub const ID: &str = "0035a1b2c3d4e5f0000000001";
pub const SECRET: &str = "K003essaiEssaiEssaiEssaiEssaiEs";
const ALL: [&str; 14] = ["bypassGovernance", "deleteBuckets", "deleteFiles", "deleteKeys", "listAllBucketNames", "listBuckets", "listFiles", "listKeys", "readBuckets", "readFiles", "shareFiles", "writeBuckets", "writeFiles", "writeKeys"];
/// Ce que Backblaze permet à une clé limitée à un espace.
const INSIDE: [&str; 7] = ["listAllBucketNames", "listBuckets", "readBuckets", "listFiles", "readFiles", "writeFiles", "deleteFiles"];

pub struct Access {
    pub secret: String,
    pub name: String,
    /// Le numéro de l'espace qu'elle ouvre, ou tous.
    pub bucket: Option<String>,
    pub can: Vec<String>,
}
#[derive(Clone)]
pub struct Version {
    pub id: String,
    /// Rien : le fichier est caché à partir de là.
    pub body: Option<Vec<u8>>,
    pub kind: String,
}
#[derive(Default)]
pub struct Bucket {
    pub id: String,
    pub public: bool,
    pub rules: Value,
    pub files: BTreeMap<String, Vec<Version>>,
}
#[derive(Default)]
pub struct State {
    pub url: String,
    /// Le vrai serveur qui range les fichiers, s'il y en a un : adresse, clé, secret.
    pub elsewhere: Option<[String; 3]>,
    pub keys: HashMap<String, Access>,
    pub buckets: HashMap<String, Bucket>,
    pub down: bool,
    /// Place offerte, en octets.
    pub cap: Option<u64>,
    /// Le début des noms qu'il refuse, sans raison.
    pub odd: Option<String>,
    /// Le temps que met chaque fichier à arriver.
    pub slow: Duration,
    /// Sa montre, par rapport à celle de ce PC.
    pub late: i64,
    /// Ce qu'on lui a demandé : « PUT morceaux/12-… ».
    pub log: Vec<String>,
    count: u64,
}
impl State {
    pub fn size(&self) -> u64 {
        self.buckets.values().flat_map(|b| b.files.values().flatten()).filter_map(|v| v.body.as_ref()).map(|b| b.len() as u64).sum()
    }
    /// Ce qu'une clé qui lit verrait.
    pub fn names(&self) -> Vec<String> {
        self.buckets.values().flat_map(|b| b.files.iter()).filter(|(_, v)| v.last().is_some_and(|v| v.body.is_some())).map(|(n, _)| n.clone()).collect()
    }
    fn next(&mut self) -> u64 {
        self.count += 1;
        self.count
    }
    fn now(&self) -> i64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64 + self.late
    }
}

pub struct Host {
    pub url: String,
    state: Arc<Mutex<State>>,
}
impl Host {
    pub fn start(port: u16) -> Self {
        let server = Arc::new(Server::http(("127.0.0.1", port)).unwrap());
        let url = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
        let owner = Access { secret: SECRET.into(), name: "essai".into(), bucket: None, can: ALL.map(String::from).to_vec() };
        let elsewhere = std::env::var("FICHIERS").ok().and_then(|f| f.split(',').map(String::from).collect::<Vec<_>>().try_into().ok());
        let state = Arc::new(Mutex::new(State { url: url.clone(), elsewhere, keys: HashMap::from([(ID.into(), owner)]), ..Default::default() }));
        for _ in 0..8 {
            let (server, state) = (server.clone(), state.clone());
            std::thread::spawn(move || {
                while let Ok(r) = server.recv() {
                    answer(r, &state);
                }
            });
        }
        Self { url, state }
    }
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn main() {
    let port = std::env::args().nth(1).and_then(|p| p.parse().ok()).expect("usage : hebergeur <port>");
    let h = Host::start(port);
    println!("prêt : {}", h.url);
    loop {
        std::thread::park();
    }
}

type Reply = (u16, String, Vec<(String, String)>, Vec<u8>);

fn answer(mut r: Request, state: &Mutex<State>) {
    let mut body = vec![];
    let _ = r.as_reader().read_to_end(&mut body);
    let header = |n: &'static str| r.headers().iter().find(|h| h.field.equiv(n)).map(|h| h.value.to_string());
    let (url, method) = (r.url().to_string(), r.method().clone());
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let slow = state.lock().unwrap().slow;
    if method == Method::Put && !slow.is_zero() {
        std::thread::sleep(slow);
    }
    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
    let length = header("Content-Length").and_then(|l| l.parse::<usize>().ok());
    let (status, kind, more, out) = if let Some(what) = path.strip_prefix("/essai/") {
        control(&mut s, what)
    } else if s.down {
        (503, "application/xml".into(), vec![], error("ServiceUnavailable", "no tomes available"))
    } else if let Some(name) = path.strip_prefix("/b2api/v3/") {
        native(&mut s, name, header("Authorization").unwrap_or_default(), &body)
    } else {
        match files(&mut s, &method, path, query, &header("Host").unwrap_or_default(), &body, length, header("Content-Type"), header("Range"), header("If-None-Match")) {
            Ok(r) => r,
            Err((code, what, why)) => (code, "application/xml".into(), vec![], error(what, why)),
        }
    };
    let date = httpdate::fmt_http_date(UNIX_EPOCH + Duration::from_secs(s.now() as u64));
    drop(s);
    let mut a = Response::from_data(out).with_status_code(status).with_chunked_threshold(usize::MAX);
    for (k, v) in [("Content-Type".to_string(), kind), ("Date".to_string(), date)].into_iter().chain(more) {
        a.add_header(Header::from_bytes(k, v).unwrap());
    }
    let _ = r.respond(a);
}

fn control(s: &mut State, what: &str) -> Reply {
    match what.split_once('/').unwrap_or((what, "")) {
        ("panne", _) => s.down = true,
        ("plein", _) => s.cap = Some(s.size()),
        ("normal", _) => (s.down, s.cap) = (false, None),
        ("oublie", _) => s.keys.retain(|id, _| id == ID),
        ("lent", ms) => s.slow = Duration::from_millis(ms.parse().unwrap_or(0)),
        _ => {}
    }
    (200, "application/json".into(), vec![], json!({ "names": s.names(), "size": s.size(), "keys": s.keys.values().map(|k| &k.name).collect::<Vec<_>>(), "log": s.log }).to_string().into_bytes())
}

fn error(code: &str, why: &str) -> Vec<u8> {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Error>\n    <Code>{code}</Code>\n    <Message>{why}</Message>\n</Error>\n").into_bytes()
}

// --- Les demandes propres à Backblaze

fn native(s: &mut State, name: &str, who: String, body: &[u8]) -> Reply {
    let say = |code: u16, v: Value| (code, "application/json".to_string(), vec![], v.to_string().into_bytes());
    let no = |code: u16, what: &str| say(code, json!({ "status": code, "code": what, "message": "" }));
    if name == "b2_authorize_account" {
        use base64::Engine;
        let given = who.strip_prefix("Basic ").and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
        let (id, secret) = given.split_once(':').unwrap_or_default();
        let Some(k) = s.keys.get(id).filter(|k| k.secret == secret) else { return no(401, "unauthorized") };
        let files = json!({
            "absoluteMinimumPartSize": 5_000_000, "apiUrl": s.url, "bucketId": k.bucket, "bucketName": null, "capabilities": k.can, "downloadUrl": s.url,
            "infoType": "storageApi", "namePrefix": null, "recommendedPartSize": 100_000_000, "s3ApiUrl": s.elsewhere.as_ref().map_or(&s.url, |e| &e[0]),
        });
        return say(200, json!({ "accountId": "5a1b2c3d4e5f", "apiInfo": { "storageApi": files }, "applicationKeyExpirationTimestamp": null, "authorizationToken": format!("jeton-{id}") }));
    }
    let Some(can) = who.strip_prefix("jeton-").and_then(|id| s.keys.get(id)).map(|k| k.can.clone()) else { return no(401, "bad_auth_token") };
    let a: Value = serde_json::from_slice(body).unwrap_or_default();
    if a["accountId"] != "5a1b2c3d4e5f" {
        return no(400, "bad_request");
    }
    let needs = match name {
        "b2_list_buckets" => "listBuckets",
        "b2_create_bucket" | "b2_update_bucket" => "writeBuckets",
        "b2_create_key" => "writeKeys",
        "b2_delete_key" => "deleteKeys",
        "b2_list_keys" => "listKeys",
        _ => return no(404, "not_found"),
    };
    if !can.iter().any(|c| c == needs) {
        return no(401, "unauthorized");
    }
    let show = |name: &str, b: &Bucket| json!({ "accountId": "5a1b2c3d4e5f", "bucketId": b.id, "bucketName": name, "bucketType": if b.public { "allPublic" } else { "allPrivate" }, "lifecycleRules": b.rules });
    match name {
        "b2_list_buckets" => say(200, json!({ "buckets": s.buckets.iter().filter(|(n, _)| a["bucketName"].is_null() || a["bucketName"] == n.as_str()).map(|(n, b)| show(n, b)).collect::<Vec<_>>() })),
        "b2_create_bucket" => {
            let name = a["bucketName"].as_str().unwrap_or_default().to_string();
            if !(6..=63).contains(&name.len()) || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') || name.starts_with("b2-") {
                return no(400, "invalid_bucket_name");
            }
            if s.buckets.contains_key(&name) {
                return no(400, "duplicate_bucket_name");
            }
            let b = Bucket { id: format!("espace{}", s.next()), public: a["bucketType"] != "allPrivate", rules: a["lifecycleRules"].clone(), files: BTreeMap::new() };
            let shown = show(&name, &b);
            s.buckets.insert(name, b);
            say(200, shown)
        }
        "b2_update_bucket" => match s.buckets.iter_mut().find(|(_, b)| a["bucketId"] == b.id.as_str()) {
            Some((n, b)) => {
                if !a["lifecycleRules"].is_null() {
                    b.rules = a["lifecycleRules"].clone();
                }
                say(200, show(n, b))
            }
            None => no(400, "bad_bucket_id"),
        },
        "b2_create_key" => {
            let can: Vec<String> = a["capabilities"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(String::from)).collect();
            let bucket = a["bucketId"].as_str().map(String::from);
            let name = a["keyName"].as_str().unwrap_or_default().to_string();
            if name.is_empty() || name.len() > 100 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') || can.iter().any(|c| !ALL.contains(&c.as_str())) || (bucket.is_some() && can.iter().any(|c| !INSIDE.contains(&c.as_str()))) {
                return no(400, "bad_request");
            }
            let n = s.next();
            let (id, secret) = (format!("0035a1b2c3d4e5f{:010}", n + 1), format!("K003{:0>27}", hex(&Sha256::digest(n.to_le_bytes())[..13])));
            let (id, secret) = s.elsewhere.clone().map_or((id, secret), |[_, k, s]| (k, s));
            let shown = json!({ "accountId": "5a1b2c3d4e5f", "applicationKeyId": id, "applicationKey": secret, "bucketId": bucket, "capabilities": can, "keyName": name });
            s.keys.insert(id, Access { secret, name, bucket, can });
            say(200, shown)
        }
        "b2_delete_key" => match s.keys.remove(a["applicationKeyId"].as_str().unwrap_or_default()) {
            Some(k) => say(200, json!({ "keyName": k.name })),
            None => no(400, "bad_request"),
        },
        _ => say(200, json!({ "keys": s.keys.iter().map(|(id, k)| json!({ "applicationKeyId": id, "bucketId": k.bucket, "keyName": k.name, "capabilities": k.can })).collect::<Vec<_>>(), "nextApplicationKeyId": null })),
    }
}

// --- Les demandes « S3 »

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn mac(key: &[u8], text: &str) -> Vec<u8> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).unwrap();
    m.update(text.as_bytes());
    m.finalize().into_bytes().to_vec()
}
fn read(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(c)) => {
                out.push(c);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn write(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// « 20130524T000000Z », en secondes.
fn seconds(t: &str) -> Option<i64> {
    let n = |a: usize, b: usize| t.get(a..b)?.parse::<i64>().ok();
    let (y, m, d, h, min, s) = (n(0, 4)?, n(4, 6)?, n(6, 8)?, n(9, 11)?, n(11, 13)?, n(13, 15)?);
    let leap = |y: i64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days: i64 = (1970..y).map(|y| if leap(y) { 366 } else { 365 }).sum::<i64>() + (1..m).map(|m| match m { 2 => 28 + i64::from(leap(y)), 4 | 6 | 9 | 11 => 30, _ => 31 }).sum::<i64>() + d - 1;
    Some(days * 86_400 + h * 3600 + min * 60 + s)
}

type Refusal = (u16, &'static str, &'static str);
const DENIED: Refusal = (403, "AccessDenied", "not entitled");

#[allow(clippy::too_many_arguments)]
fn files(s: &mut State, method: &Method, path: &str, query: &str, host: &str, body: &[u8], length: Option<usize>, kind: Option<String>, range: Option<String>, known: Option<String>) -> Result<Reply, Refusal> {
    let mut asked: Vec<(String, String)> = query.split('&').filter(|p| !p.is_empty()).map(|p| p.split_once('=').unwrap_or((p, ""))).map(|(k, v)| (read(k), read(v))).collect();
    let get = |n: &str| asked.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
    // La signature, refaite de zéro.
    let (who, at, lasts) = (get("X-Amz-Credential").ok_or(DENIED)?, get("X-Amz-Date").ok_or(DENIED)?, get("X-Amz-Expires").and_then(|e| e.parse::<i64>().ok()).ok_or(DENIED)?);
    let parts: Vec<&str> = who.split('/').collect();
    let [id, day, region, "s3", "aws4_request"] = parts[..] else { return Err((400, "AuthorizationQueryParametersError", "bad credential")) };
    let k = s.keys.get(id).ok_or((403, "InvalidAccessKeyId", "The key is not valid"))?;
    let given = get("X-Amz-Signature").ok_or(DENIED)?;
    let sent = seconds(&at).ok_or(DENIED)?;
    if region != "essai" || !at.starts_with(day) || get("X-Amz-Algorithm").as_deref() != Some("AWS4-HMAC-SHA256") || get("X-Amz-SignedHeaders").as_deref() != Some("host") || !(1..=604_800).contains(&lasts) {
        return Err((400, "AuthorizationQueryParametersError", "bad parameters"));
    }
    if sent > s.now() + 900 {
        return Err((403, "RequestTimeTooSkewed", "The difference between the request time and the current time is too large."));
    }
    if s.now() > sent + lasts {
        return Err((403, "AccessDenied", "Request has expired"));
    }
    asked.retain(|(k, _)| k != "X-Amz-Signature");
    let mut canonical: Vec<String> = asked.iter().map(|(k, v)| format!("{}={}", write(k), write(v))).collect();
    canonical.sort();
    let place: String = path.split('/').map(|p| write(&read(p))).collect::<Vec<_>>().join("/");
    let text = [method.as_str(), &place, &canonical.join("&"), &format!("host:{host}"), "", "host", "UNSIGNED-PAYLOAD"].join("\n");
    let text = ["AWS4-HMAC-SHA256", &at, &format!("{day}/{region}/s3/aws4_request"), &hex(&Sha256::digest(text.as_bytes()))].join("\n");
    let key = mac(&mac(&mac(&mac(format!("AWS4{}", k.secret).as_bytes(), day), region), "s3"), "aws4_request");
    if hex(&mac(&key, &text)) != given {
        return Err((403, "SignatureDoesNotMatch", "Signature validation failed"));
    }
    let get = |n: &str| asked.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());

    let (bucket, name) = path.trim_start_matches('/').split_once('/').unwrap_or((path.trim_start_matches('/'), ""));
    let name = read(name);
    let needs = match (method, name.is_empty()) {
        (Method::Get | Method::Head, false) => "readFiles",
        (Method::Get, true) => "listFiles",
        (Method::Put, false) => "writeFiles",
        (Method::Delete, false) => "deleteFiles",
        _ => return Err((405, "MethodNotAllowed", "")),
    };
    let own = s.buckets.get(bucket).map(|b| b.id.clone()).ok_or((404, "NoSuchBucket", "The specified bucket does not exist"))?;
    if !k.can.iter().any(|c| c == needs) || k.bucket.as_ref().is_some_and(|b| *b != own) {
        return Err(DENIED);
    }
    s.log.push(format!("{method} {}", if name.is_empty() { "liste" } else { &name }));
    let version = format!("v{:04}", s.next());
    let (size, cap, odd) = (s.size(), s.cap, s.odd.clone());
    let b = s.buckets.get_mut(bucket).expect("il vient d'être trouvé");
    match needs {
        "writeFiles" => {
            if length != Some(body.len()) {
                return Err((400, "IncompleteBody", ""));
            }
            if odd.is_some_and(|o| name.starts_with(&o)) {
                return Err((400, "InvalidRequest", "this name is not welcome here"));
            }
            if cap.is_some_and(|c| size + body.len() as u64 > c) {
                return Err((403, "AccessDenied", "Cannot upload files, storage cap exceeded. See the Caps &amp; Alerts page to increase your cap."));
            }
            b.files.entry(name).or_default().push(Version { id: version.clone(), body: Some(body.to_vec()), kind: kind.unwrap_or_default() });
            Ok((200, String::new(), vec![("x-amz-version-id".into(), version), ("ETag".into(), format!("\"{}\"", &hex(&Sha256::digest(body))[..32]))], vec![]))
        }
        "deleteFiles" => {
            let all = b.files.entry(name.clone()).or_default();
            match get("versionId") {
                Some(v) => all.retain(|x| x.id != v),
                None => all.push(Version { id: version, body: None, kind: String::new() }),
            }
            if b.files[&name].is_empty() {
                b.files.remove(&name);
            }
            Ok((204, String::new(), vec![], vec![]))
        }
        "listFiles" => {
            // Par petits paquets, pour que la suite soit demandée.
            let most = get("max-keys").and_then(|m| m.parse().ok()).unwrap_or(1000usize).min(5);
            let after = (get("key-marker").unwrap_or_default(), get("version-id-marker").unwrap_or_default());
            let mut all: Vec<(&String, &Version, bool)> = b.files.iter().flat_map(|(n, v)| v.iter().rev().enumerate().map(move |(i, v)| (n, v, i == 0))).collect();
            if !after.0.is_empty() {
                let from = all.iter().position(|(n, v, _)| **n == after.0 && v.id == after.1).map_or(0, |i| i + 1);
                all.drain(..from);
            }
            let cut = all.len() > most;
            all.truncate(most);
            let mut x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ListVersionsResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Name>{bucket}</Name><MaxKeys>{most}</MaxKeys><IsTruncated>{cut}</IsTruncated>");
            for (n, v, latest) in &all {
                let tag = if v.body.is_some() { "Version" } else { "DeleteMarker" };
                x += &format!("<{tag}><Key>{n}</Key><VersionId>{}</VersionId><IsLatest>{latest}</IsLatest><LastModified>2027-01-01T00:00:00.000Z</LastModified>", v.id);
                if let Some(b) = &v.body {
                    x += &format!("<Size>{}</Size>", b.len());
                }
                x += &format!("</{tag}>");
            }
            if let Some((n, v, _)) = all.last().filter(|_| cut) {
                x += &format!("<NextKeyMarker>{n}</NextKeyMarker><NextVersionIdMarker>{}</NextVersionIdMarker>", v.id);
            }
            Ok((200, "application/xml".into(), vec![], (x + "</ListVersionsResult>").into_bytes()))
        }
        _ => {
            let v = b.files.get(&name).and_then(|v| v.last()).ok_or((404, "NoSuchKey", "The specified key does not exist."))?;
            let whole = v.body.clone().ok_or((404, "NoSuchKey", "The specified key does not exist."))?;
            let tag = format!("\"{}\"", &hex(&Sha256::digest(&whole))[..32]);
            if known.is_some_and(|k| k == tag) {
                return Ok((304, String::new(), vec![("ETag".into(), tag)], vec![]));
            }
            let more = vec![("ETag".to_string(), tag), ("Accept-Ranges".to_string(), "bytes".to_string())];
            let part = range.and_then(|r| r.strip_prefix("bytes=").and_then(|r| r.split_once('-')).map(|(a, z)| (a.parse().unwrap_or(0usize), z.parse().unwrap_or(usize::MAX).min(whole.len().saturating_sub(1)))));
            match part {
                Some((a, z)) if a <= z => Ok((206, v.kind.clone(), [more, vec![("Content-Range".into(), format!("bytes {a}-{z}/{}", whole.len()))]].concat(), whole[a..=z].to_vec())),
                Some(_) => Err((416, "InvalidRange", "")),
                None => Ok((200, v.kind.clone(), more, whole)),
            }
        }
    }
}
