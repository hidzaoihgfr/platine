//! Ce qui est propre à Backblaze : créer l'espace privé, et des clés qui n'ouvrent que lui.
use super::s3::{self, Key, Trouble};
use base64::Engine;
use serde_json::{json, Value};

pub const HOST: &str = "https://api.backblazeb2.com";

/// Un moment passé avec Backblaze, au nom de la personne.
pub struct Session {
    agent: ureq::Agent,
    api: String,
    token: String,
    account: String,
    /// Là où se rangent les fichiers.
    pub files: String,
    can: Vec<String>,
    /// Vrai si la clé n'ouvre qu'un espace déjà choisi : Platine veut le sien, pour ne rien mélanger.
    narrow: bool,
}

pub fn enter(host: &str, key: &Key) -> Result<Session, Trouble> {
    let agent = s3::agent(host);
    let who = base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", key.id, key.secret));
    let r = s3::answer(agent.get(&format!("{host}/b2api/v3/b2_authorize_account")).set("Authorization", &format!("Basic {who}")).call())?;
    let a: Value = r.into_json().map_err(|_| Trouble::Away)?;
    let files = &a["apiInfo"]["storageApi"];
    let text = |v: &Value| v.as_str().map(|s| s.trim_end_matches('/').to_string()).ok_or_else(|| Trouble::Other("réponse incomplète".into()));
    Ok(Session {
        agent,
        api: text(&files["apiUrl"])?,
        token: text(&a["authorizationToken"])?,
        account: text(&a["accountId"])?,
        files: text(&files["s3ApiUrl"])?,
        narrow: !files["bucketId"].is_null(),
        can: files["capabilities"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(String::from)).collect(),
    })
}

/// La région se lit dans l'adresse : « s3.eu-central-003.backblazeb2.com ».
pub fn region(files: &str) -> String {
    let host = files.split("://").last().unwrap_or_default();
    match host.split('.').collect::<Vec<_>>()[..] {
        ["s3", region, _, ..] => region.into(),
        _ => "essai".into(),
    }
}

impl Session {
    fn can(&self, all: &[&str]) -> bool {
        all.iter().all(|c| self.can.iter().any(|x| x == c))
    }
    /// Faux si la clé ne permet pas de créer un espace et de s'en servir.
    pub fn is_enough(&self) -> bool {
        !self.narrow && self.can(&["writeBuckets", "listBuckets", "writeFiles", "readFiles", "listFiles", "deleteFiles"])
    }
    /// Vrai si elle peut en créer de plus limitées. Sinon, c'est elle qui servira partout.
    pub fn makes_keys(&self) -> bool {
        self.can(&["writeKeys", "deleteKeys", "listKeys"])
    }

    fn ask(&self, name: &str, mut body: Value) -> Result<Value, Trouble> {
        body["accountId"] = json!(self.account);
        s3::answer(self.agent.post(&format!("{}/b2api/v3/{name}", self.api)).set("Authorization", &self.token).send_json(body))?.into_json().map_err(|_| Trouble::Away)
    }

    /// L'espace de ce nom, créé s'il n'existe pas encore. Ce qui y est remplacé ou effacé ne s'y accumule pas.
    pub fn bucket(&self, name: &str) -> Result<String, Trouble> {
        let rules = json!([{ "daysFromHidingToDeleting": 1, "daysFromUploadingToHiding": null, "fileNamePrefix": "" }]);
        let known = self.ask("b2_list_buckets", json!({ "bucketName": name }))?;
        let b = match known["buckets"][0]["bucketId"].as_str() {
            Some(id) => self.ask("b2_update_bucket", json!({ "bucketId": id, "bucketType": "allPrivate", "lifecycleRules": rules }))?,
            None => self.ask("b2_create_bucket", json!({ "bucketName": name, "bucketType": "allPrivate", "lifecycleRules": rules }))?,
        };
        b["bucketId"].as_str().map(String::from).ok_or_else(|| Trouble::Other("espace sans numéro".into()))
    }

    /// Les espaces d'un autre Platine sur ce compte : un ancien PC, ou un Windows réinstallé. Le nôtre n'y est pas, ni ce qui n'est pas à Platine.
    pub fn others(&self, ours: &str) -> Result<Vec<(String, String)>, Trouble> {
        let all = self.ask("b2_list_buckets", json!({}))?;
        let text = |b: &Value, k: &str| b[k].as_str().unwrap_or_default().to_string();
        let is_platine = |n: &str| n.strip_prefix("platine-").is_some_and(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()));
        Ok(all["buckets"].as_array().into_iter().flatten().map(|b| (text(b, "bucketId"), text(b, "bucketName"))).filter(|(_, n)| n != ours && is_platine(n)).collect())
    }

    /// Demande à Backblaze d'effacer lui-même ces fichiers-là, dans les deux jours : ce PC peut s'éteindre.
    pub fn empty(&self, bucket: &str, starts: &[&str]) -> Result<(), Trouble> {
        let rules: Vec<Value> = starts.iter().map(|s| json!({ "daysFromHidingToDeleting": 1, "daysFromUploadingToHiding": 1, "fileNamePrefix": s })).collect();
        self.ask("b2_update_bucket", json!({ "bucketId": bucket, "lifecycleRules": rules })).map(drop)
    }

    /// Une clé pour cet espace, et rien d'autre.
    pub fn create_key(&self, name: &str, bucket: &str, write: bool) -> Result<Key, Trouble> {
        let can: &[&str] = if write { &["listBuckets", "listFiles", "readFiles", "writeFiles", "deleteFiles"] } else { &["listBuckets", "listFiles", "readFiles"] };
        let k = self.ask("b2_create_key", json!({ "keyName": name, "bucketId": bucket, "capabilities": can }))?;
        match (k["applicationKeyId"].as_str(), k["applicationKey"].as_str()) {
            (Some(id), Some(secret)) => Ok(Key { id: id.into(), secret: secret.into() }),
            _ => Err(Trouble::Other("clé incomplète".into())),
        }
    }

    pub fn delete_key(&self, id: &str) -> Result<(), Trouble> {
        // Déjà retirée : c'est ce qu'on voulait.
        match self.ask("b2_delete_key", json!({ "applicationKeyId": id })) {
            Ok(_) | Err(Trouble::Gone | Trouble::Other(_)) => Ok(()),
            Err(t) => Err(t),
        }
    }

    /// Les clés que Platine avait créées pour cet espace.
    pub fn our_keys(&self, bucket: &str) -> Result<Vec<String>, Trouble> {
        if !self.makes_keys() {
            return Ok(vec![]);
        }
        let all = self.ask("b2_list_keys", json!({ "maxKeyCount": 1000 }))?;
        Ok(all["keys"].as_array().into_iter().flatten().filter(|k| k["bucketId"] == bucket && k["keyName"].as_str().is_some_and(|n| n.starts_with("platine-"))).filter_map(|k| k["applicationKeyId"].as_str().map(String::from)).collect())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn regions() {
        assert_eq!(super::region("https://s3.eu-central-003.backblazeb2.com"), "eu-central-003");
        assert_eq!(super::region("http://127.0.0.1:4950"), "essai");
    }
}
