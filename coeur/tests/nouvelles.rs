//! Les nouvelles versions, avec un faux GitHub.
use coeur::Core;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

fn digest(b: &[u8]) -> String {
    format!("sha256:{}", Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect::<String>())
}

#[derive(Default, Clone)]
struct Page {
    version: String,
    setup: Vec<u8>,
    phone: Option<Vec<u8>>,
    /// Le fichier qui arrive n'est pas celui que la page annonce.
    spoiled: bool,
    /// Ce que la page répond à la place, si elle ne va pas bien.
    down: Option<u16>,
    asked: Vec<String>,
}
struct Github {
    page: Arc<Mutex<Page>>,
    url: String,
}
impl Github {
    fn start(p: Page) -> Self {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.server_addr());
        let (page, base) = (Arc::new(Mutex::new(p)), url.clone());
        let shared = page.clone();
        std::thread::spawn(move || {
            for r in server.incoming_requests() {
                let mut p = shared.lock().unwrap();
                p.asked.push(r.url().into());
                let asset = |name: &str, b: &[u8]| json!({ "name": name, "size": b.len(), "digest": digest(b), "browser_download_url": format!("{base}/v{}/{name}", p.version) });
                let body = match r.url() {
                    _ if p.down.is_some() => {
                        let _ = r.respond(tiny_http::Response::empty(p.down.unwrap()));
                        continue;
                    }
                    "/latest" => {
                        let mut assets = vec![asset("Platine-setup.exe", &p.setup)];
                        assets.extend(p.phone.as_ref().map(|b| asset("Platine.ipa", b)));
                        json!({ "tag_name": format!("v{}", p.version), "body": "- Une chose\n- Une autre", "assets": assets }).to_string().into_bytes()
                    }
                    u if u.ends_with("setup.exe") && p.spoiled => vec![0; p.setup.len()],
                    u if u.ends_with("setup.exe") => p.setup.clone(),
                    _ => p.phone.clone().unwrap_or_default(),
                };
                let _ = r.respond(tiny_http::Response::from_data(body));
            }
        });
        Self { page, url }
    }
    fn set(&self, f: impl Fn(&mut Page)) {
        f(&mut self.page.lock().unwrap());
    }
}

fn platine(data: &Path, mine: &str, g: &Github) -> Arc<Core> {
    let core = Core::open(data).unwrap();
    core.follow_news(mine, data, Some(format!("{}/latest", g.url)));
    core
}
fn status(core: &Arc<Core>) -> Value {
    core.call("update", &json!({})).unwrap()
}
fn until(what: &str, f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(10), "{what} : trop long");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_next_version_comes_by_itself() {
    let (tmp, g) = (tempfile::tempdir().unwrap(), Github::start(Page { version: "0.5.0".into(), setup: b"un installateur".repeat(900), ..Default::default() }));
    let core = platine(tmp.path(), "0.4.0", &g);
    until("elle arrive", || status(&core)["ready"] == true);
    let s = status(&core);
    assert_eq!((&s["mine"], &s["next"], &s["notes"], &s["error"]), (&json!("0.4.0"), &json!("0.5.0"), &json!(["Une chose", "Une autre"]), &Value::Null));
    let (version, file) = core.next_version(true).unwrap();
    assert_eq!((version.as_str(), fs::read(&file).unwrap()), ("0.5.0", b"un installateur".repeat(900)));
    // Une plus récente encore : l'ancienne ne reste pas.
    g.set(|p| (p.version, p.setup) = ("0.6.0".into(), b"le suivant".to_vec()));
    core.call("update_look", &json!({})).unwrap();
    let (version, next) = core.next_version(true).unwrap();
    assert!(version == "0.6.0" && !file.exists() && next.exists());
    // Elle attend toujours au lancement suivant, même sans internet.
    drop(core);
    g.set(|p| p.down = Some(503));
    let core = platine(tmp.path(), "0.4.0", &g);
    assert_eq!((&status(&core)["next"], &status(&core)["ready"]), (&json!("0.6.0"), &json!(true)));
    until("la panne se voit", || status(&core)["error"].as_str().is_some_and(|e| e.contains("internet")));
    assert_eq!(core.next_version(true).unwrap().0, "0.6.0");
    // GitHub qui refuse n'est pas une panne d'internet : la bonne raison, ou l'on chercherait au mauvais endroit.
    for no in [403, 429] {
        g.set(|p| p.down = Some(no));
        assert!(core.call("update_look", &json!({})).unwrap_err().0.contains("trop de demandes"), "{no}");
    }
    // Abîmée sur le disque, elle ne s'installe pas.
    fs::write(&next, b"autre chose").unwrap();
    assert!(core.next_version(true).is_none());
    // Installée : plus rien n'attend.
    drop(core);
    g.set(|p| p.down = None);
    let core = platine(tmp.path(), "0.6.0", &g);
    until("à jour", || status(&core)["at"].is_i64());
    assert_eq!((&status(&core)["next"], &status(&core)["ready"], &status(&core)["notes"][0]), (&Value::Null, &json!(false), &json!("Une chose")));
    assert!(core.next_version(true).is_none() && !next.exists());
}

#[test]
fn nothing_doubtful_gets_in() {
    let (tmp, g) = (tempfile::tempdir().unwrap(), Github::start(Page { version: "0.5.0".into(), setup: b"un installateur".to_vec(), spoiled: true, ..Default::default() }));
    let core = platine(tmp.path(), "0.4.0", &g);
    until("le dégât se voit", || status(&core)["error"].as_str().is_some_and(|e| e.contains("abîmée")));
    assert!(core.next_version(false).is_none() && status(&core)["ready"] == false);
    assert!(fs::read_dir(tmp.path().join("mise-a-jour")).unwrap().next().is_none(), "rien ne traîne");
    // La personne n'en veut pas toute seule : elle peut encore la demander.
    core.call("update_auto", &json!({ "on": false })).unwrap();
    g.set(|p| p.spoiled = false);
    assert_eq!(core.call("update_look", &json!({})).unwrap()["ready"], true);
    assert!(core.next_version(true).is_none() && core.next_version(false).is_some());
    drop(core);
    g.set(|p| p.asked.clear());
    let core = platine(tmp.path(), "0.4.0", &g);
    std::thread::sleep(Duration::from_millis(400));
    assert!(g.page.lock().unwrap().asked.is_empty(), "il ne demande plus rien de lui-même");
    assert_eq!(status(&core)["auto"], false);
}

#[test]
fn the_iphone_app_is_kept_at_hand() {
    let (tmp, g) = (tempfile::tempdir().unwrap(), Github::start(Page { version: "0.4.0".into(), setup: b"x".to_vec(), ..Default::default() }));
    let core = platine(tmp.path(), "0.4.0", &g);
    until("il a regardé", || status(&core)["at"].is_i64());
    // L'appli de l'iPhone arrive parfois un peu après celle du PC.
    assert!(core.phone_app(tmp.path()).unwrap_err().0.contains("pas encore"));
    assert_eq!(core.call("phone", &json!({})).unwrap()["app"], Value::Null);
    g.set(|p| p.phone = Some(b"une appli".to_vec()));
    let file = core.phone_app(tmp.path()).unwrap();
    assert_eq!((file.file_name().unwrap().to_str().unwrap(), fs::read(&file).unwrap()), ("Platine-0.4.0.ipa", b"une appli".to_vec()));
    assert_eq!(core.call("phone", &json!({})).unwrap()["app"], "0.4.0");
}
