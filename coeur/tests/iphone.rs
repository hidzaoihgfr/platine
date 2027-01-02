//! Un iPhone imité, avec ses propres calculs : il se relie, écoute, change des choses, et se fait refuser quand il le faut.
use coeur::Core;
use hmac::{Hmac, Mac};
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    tag::{Accessor, Tag},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        Arc, Mutex, MutexGuard,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const ID: &str = "11111111-2222-3333-4444-555555555555";

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn mac(key: &[u8], parts: &[&str]) -> Vec<u8> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).unwrap();
    m.update(parts.join("\n").as_bytes());
    m.finalize().into_bytes().to_vec()
}
fn seconds() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
}

struct Answer {
    status: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}
impl Answer {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("pas du JSON : {}", String::from_utf8_lossy(&self.body)))
    }
}
fn send(r: ureq::Request, body: Option<&[u8]>) -> Answer {
    let r = match body {
        Some(b) => r.set("Content-Type", "application/json").send_bytes(b),
        None => r.call(),
    };
    let r = match r {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r,
        Err(e) => panic!("{e}"),
    };
    let (status, headers) = (r.status(), r.headers_names().into_iter().filter_map(|n| r.header(&n).map(|v| (n.to_lowercase(), v.to_string()))).collect());
    let mut out = vec![];
    r.into_reader().read_to_end(&mut out).unwrap();
    Answer { status, headers, body: out }
}

/// Ce que l'iPhone retient après s'être relié.
struct Phone {
    base: String,
    key: Vec<u8>,
    /// Décale son heure, pour voir.
    late: i64,
}
impl Phone {
    fn url(&self, method: &str, path: &str, body: &[u8]) -> String {
        let t = (seconds() - self.late).to_string();
        format!("{}{path}?a={ID}&t={t}&s={}", self.base, hex(&mac(&self.key, &[method, path, &t, &hex(&Sha256::digest(body))])))
    }
    fn get(&self, path: &str, headers: &[(&str, &str)]) -> Answer {
        send(headers.iter().fold(ureq::get(&self.url("GET", path, b"")), |r, (k, v)| r.set(k, v)), None)
    }
    fn order(&self, name: &str, args: Value) -> Answer {
        let (path, body) = (format!("/commande/{name}"), args.to_string());
        send(ureq::post(&self.url("POST", &path, body.as_bytes())), Some(body.as_bytes()))
    }
}

/// Un petit morceau, avec son titre.
fn put(music: &Path, kind: &str, title: &str) {
    let to = music.join(format!("{title}.{kind}"));
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/sons/son.{kind}")), &to).unwrap();
    let mut f = lofty::read_from_path(&to).unwrap();
    let mut t = Tag::new(f.primary_tag_type());
    t.set_title(title.into());
    t.set_artist("Nora Velin".into());
    f.clear();
    f.insert_tag(t);
    f.save_to_path(&to, WriteOptions::default()).unwrap();
}

/// Chacun son tour : il n'y a qu'une porte par PC.
static TURN: Mutex<()> = Mutex::new(());

struct Pc {
    tmp: tempfile::TempDir,
    core: Arc<Core>,
    _turn: MutexGuard<'static, ()>,
}
impl Pc {
    fn new() -> Self {
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let music = tmp.path().join("Ma musique");
        fs::create_dir(&music).unwrap();
        for (kind, title) in [("mp3", "Marée haute"), ("flac", "Été"), ("ogg", "Éclipse")] {
            put(&music, kind, title);
        }
        let core = Core::open(&tmp.path().join("données")).unwrap();
        let pc = Self { tmp, core, _turn: turn };
        pc.call("add_folder", json!({ "path": music }));
        pc.wait();
        pc
    }
    fn call(&self, name: &str, args: Value) -> Value {
        self.core.call(name, &args).unwrap_or_else(|e| panic!("{name} : {e}"))
    }
    fn wait(&self) {
        let start = Instant::now();
        while self.call("scan_status", json!({}))["running"] == true {
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.call("phone", json!({}))["port"])
    }
    /// Ce que l'appareil photo lirait.
    fn link(&self) -> HashMap<String, String> {
        self.call("phone_invite", json!({}));
        let s = self.call("phone", json!({}));
        let link = s["invitation"]["link"].as_str().unwrap();
        assert!(s["invitation"]["qr"]["path"].as_str().unwrap().len() > 1000 && s["invitation"]["seconds"].as_u64().unwrap() > 590);
        link.strip_prefix("platine://relier?").unwrap().split('&').map(|p| p.split_once('=').unwrap()).map(|(k, v)| (k.into(), v.into())).collect()
    }
    fn pair(&self, code: &str, proof: Option<&str>) -> Answer {
        let (t, name) = (seconds(), "iPhone d'essai");
        let proof = proof.map(String::from).unwrap_or_else(|| hex(&mac(code.as_bytes(), &["relier", ID, name, &t.to_string()])));
        send(ureq::post(&format!("{}/relier", self.base())), Some(json!({ "id": ID, "name": name, "time": t, "proof": proof }).to_string().as_bytes()))
    }
    fn phone(&self) -> Phone {
        let code = self.link()["c"].clone();
        let r = self.pair(&code, None);
        assert_eq!(r.status, 200);
        assert_eq!(r.json()["proof"], hex(&mac(code.as_bytes(), &["pc", ID])), "le PC prouve qu'il connaît le code");
        Phone { base: self.base(), key: mac(code.as_bytes(), &["appareil", ID]), late: 0 }
    }
    fn id(&self, title: &str) -> i64 {
        self.call("library", json!({}))["tracks"].as_array().unwrap().iter().find(|t| t["title"] == title).unwrap()["id"].as_i64().unwrap()
    }
}
impl Drop for Pc {
    fn drop(&mut self) {
        self.core.stop_phones();
    }
}

#[test]
fn a_code_serves_once() {
    let pc = Pc::new();
    assert_eq!(pc.call("phone", json!({}))["open"], false, "rien n'écoute tant qu'on n'a rien demandé");
    let link = pc.link();
    let code = &link["c"];
    assert!(code.len() == 16 && !link["i"].is_empty() && link["p"].parse::<u16>().is_ok());
    assert_eq!(pc.pair("AAAAAAAAAAAAAAAA", None).status, 400);
    assert_eq!(pc.pair(code, None).status, 200);
    let s = pc.call("phone", json!({}));
    assert_eq!((&s["invitation"], s["devices"].as_array().unwrap().len(), &s["devices"][0]["name"]), (&Value::Null, 1, &json!("iPhone d'essai")));
    let again = pc.pair(code, None);
    assert_eq!(again.status, 400);
    assert!(again.json()["error"].as_str().unwrap().contains("nouveau code"));
    // Un nouveau code remplace l'ancien, et se retire.
    let (first, second) = (pc.link()["c"].clone(), pc.link()["c"].clone());
    assert_ne!(first, second);
    assert_eq!(pc.pair(&first, None).status, 400);
    pc.call("phone_cancel", json!({}));
    assert_eq!(pc.pair(&second, None).status, 400);
}

#[test]
fn guessing_ends_quickly() {
    let pc = Pc::new();
    let code = pc.link()["c"].clone();
    for _ in 0..10 {
        assert_eq!(pc.pair(&code, Some("00")).status, 400);
    }
    assert_eq!(pc.pair(&code, None).status, 400, "après dix essais, même le bon code ne sert plus");
    assert_eq!(pc.call("phone", json!({}))["invitation"], Value::Null);
}

#[test]
fn listens() {
    let pc = Pc::new();
    let p = pc.phone();
    let l = p.get("/bibliotheque", &[("Accept-Encoding", "identity")]);
    assert_eq!(l.status, 200);
    let text = String::from_utf8(l.body.clone()).unwrap();
    assert!(!text.contains("Ma musique") && !text.contains(pc.tmp.path().to_str().unwrap()), "les dossiers du PC ne regardent que lui");
    let library = l.json();
    assert_eq!(library["tracks"].as_array().unwrap().len(), 3);
    assert!(library["tracks"].as_array().unwrap().iter().any(|t| t["kind"] == "flac" && t["size"].as_u64().unwrap() > 1000));
    // Rien de neuf : rien à renvoyer.
    assert_eq!(p.get("/bibliotheque", &[("If-None-Match", &l.headers["etag"])]).status, 304);
    let packed = p.get("/bibliotheque", &[("Accept-Encoding", "gzip, deflate")]);
    assert!(packed.headers["content-encoding"] == "gzip" && packed.body.starts_with(&[0x1f, 0x8b]) && packed.body.len() < l.body.len());

    let (id, whole) = (pc.id("Marée haute"), fs::read(pc.tmp.path().join("Ma musique/Marée haute.mp3")).unwrap());
    let path = format!("/audio/{id}.mp3");
    assert!(!pc.core.plays_for_phones());
    let all = p.get(&path, &[]);
    assert!(all.status == 200 && all.body == whole && all.headers["content-type"] == "audio/mpeg" && all.headers["accept-ranges"] == "bytes");
    assert!(pc.core.plays_for_phones(), "le PC ne doit pas s'endormir");
    // Comme le lecteur d'Apple : deux octets pour voir, puis le reste.
    for (range, from, to) in [("bytes=0-1", 0, 1), ("bytes=500-", 500, whole.len() - 1), ("bytes=100-199", 100, 199), ("bytes=-10", whole.len() - 10, whole.len() - 1), ("bytes=0-99999999", 0, whole.len() - 1)] {
        let r = p.get(&path, &[("Range", range)]);
        assert_eq!((r.status, &r.headers["content-range"]), (206, &format!("bytes {from}-{to}/{}", whole.len())), "{range}");
        assert!(r.body == whole[from..=to], "{range}");
    }
    assert_eq!(p.get(&path, &[("Range", "bytes=99999999-")]).status, 416);
    assert_eq!(p.get("/audio/999.mp3", &[]).status, 404);
    assert_eq!(p.get("/audio/abc", &[]).status, 404);
    assert_eq!(p.get("/pochette/..%2F..%2Fbibliotheque", &[]).status, 404);
    // Le fichier est parti depuis.
    fs::remove_file(pc.tmp.path().join("Ma musique/Marée haute.mp3")).unwrap();
    assert_eq!(p.get(&path, &[]).status, 404);
}

#[test]
fn changes_things() {
    let pc = Pc::new();
    let p = pc.phone();
    let before = pc.call("scan_status", json!({}))["changes"].as_u64().unwrap();
    let (a, b) = (pc.id("Marée haute"), pc.id("Été"));
    assert_eq!(p.order("set_favorite", json!({ "id": a, "on": true })).status, 200);
    let list = p.order("create_playlist", json!({ "name": "Du soir", "tracks": [a] })).json()["ok"].as_i64().unwrap();
    assert_eq!(p.order("add_to_playlist", json!({ "id": list, "tracks": [b] })).status, 200);
    assert_eq!(p.order("count_play", json!({ "id": b })).status, 200);
    let l = pc.call("library", json!({}));
    assert_eq!(l["playlists"][0]["tracks"], json!([a, b]));
    assert!(l["tracks"].as_array().unwrap().iter().any(|t| t["id"] == a && t["favorite"].is_i64()));
    assert!(pc.call("scan_status", json!({}))["changes"].as_u64().unwrap() > before, "l'écran du PC doit se mettre à jour");
    // Demander où en est la recherche ne change rien : l'écran du PC n'a pas à tout relire.
    let now = pc.call("scan_status", json!({}))["changes"].clone();
    assert_eq!(p.order("scan_status", json!({})).json()["ok"]["changes"], now);
    assert_eq!(pc.call("scan_status", json!({}))["changes"], now);
    // Une erreur du cœur arrive avec sa phrase.
    let e = p.order("create_playlist", json!({ "name": " ", "tracks": [] }));
    assert!(e.status == 400 && e.json()["error"].as_str().unwrap().len() > 10);
    // Ce qui reste l'affaire du PC.
    for name in ["add_folder", "remove_folder", "phone_invite", "phone_forget", "phone", "set_note", "library"] {
        assert_eq!(p.order(name, json!({ "path": "/", "id": ID })).status, 403, "{name}");
    }
}

/// L'iPhone dit sa version ; le PC et lui savent alors s'il en existe une plus récente.
#[test]
fn says_which_version_it_runs() {
    let pc = Pc::new();
    let p = pc.phone();
    let d = || pc.call("phone", json!({}))["devices"][0].clone();
    assert_eq!((&d()["app"], &d()["old"]), (&Value::Null, &json!(false)), "rien de plus récent n'est connu");
    let piece = json!({ "url": "https://x/", "size": 1, "digest": "00" });
    pc.call("set_note", json!({ "key": "news", "value": { "version": "0.4.0", "notes": [], "setup": null, "phone": piece } }));
    pc.core.follow_news("0.4.0", &std::env::temp_dir(), Some("http://127.0.0.1:1/latest".into()));
    assert_eq!(d()["old"], true, "les premières ne disaient pas leur numéro");
    assert_eq!(p.get("/bibliotheque", &[]).json()["app"], "0.4.0");
    p.get("/bibliotheque", &[("Platine", "0.3.9")]);
    assert_eq!((&d()["app"], &d()["old"]), (&json!("0.3.9"), &json!(true)));
    p.get("/bibliotheque", &[("Platine", "0.4.0")]);
    assert_eq!((&d()["app"], &d()["old"]), (&json!("0.4.0"), &json!(false)));
}

#[test]
fn strangers_stay_out() {
    let pc = Pc::new();
    let p = pc.phone();
    let id = pc.id("Marée haute");
    let path = format!("/audio/{id}.mp3");
    let why = |a: Answer| (a.status, a.json()["error"].as_str().unwrap().to_string());
    let no = |w: &str| (401, w.to_string());
    for path in ["/bibliotheque", &path, "/pochette/abc"] {
        assert_eq!(why(send(ureq::get(&format!("{}{path}", p.base)), None)), no("signature"), "{path}");
        assert_eq!(why(send(ureq::get(&format!("{}{path}?a={ID}&t={}&s=00", p.base, seconds())), None)), no("signature"), "{path}");
    }
    assert_eq!(send(ureq::post(&format!("{}/commande/set_favorite", p.base)), Some(b"{}")).status, 401);
    // La signature d'un morceau n'ouvre pas les autres, et celle d'un ordre ne sert pas à en donner un autre.
    assert_eq!(why(send(ureq::get(&p.url("GET", &path, b"").replace(&format!("/{id}."), &format!("/{}.", pc.id("Été")))), None)), no("signature"));
    let body = json!({ "id": id, "on": true }).to_string();
    let url = p.url("POST", "/commande/set_favorite", body.as_bytes());
    assert_eq!(why(send(ureq::post(&url), Some(json!({ "id": id, "on": false }).to_string().as_bytes()))), no("signature"));
    // Une adresse de morceau reste bonne une journée, pas un ordre.
    let old = |late| Phone { base: p.base.clone(), key: p.key.clone(), late };
    assert_eq!(old(20 * 3600).get(&path, &[]).status, 200);
    assert_eq!(why(old(30 * 3600).get(&path, &[])), no("heure"));
    let late = old(3600).order("set_favorite", json!({ "id": id, "on": true }));
    assert!((late.json()["time"].as_i64().unwrap() - seconds()).abs() < 5, "l'iPhone peut se remettre à l'heure");
    assert_eq!(why(late), no("heure"));
    let other = Phone { base: p.base.clone(), key: vec![7; 32], late: 0 };
    assert_eq!(why(other.get("/bibliotheque", &[])), no("signature"));
    // Retiré sur le PC : dehors aussitôt.
    pc.call("phone_forget", json!({ "id": ID }));
    assert_eq!(why(p.get("/bibliotheque", &[])), no("inconnu"));
    assert_eq!(pc.call("phone", json!({}))["devices"], json!([]));
}

/// Un voisin curieux sur le Wi-Fi, ou un iPhone détraqué : aucune demande, même absurde, ne fait trébucher la porte.
#[test]
fn absurd_demands() {
    static FALLS: AtomicUsize = AtomicUsize::new(0);
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        if std::thread::current().name() == Some("iphone") {
            FALLS.fetch_add(1, Relaxed);
        }
        before(i);
    }));
    let pc = Pc::new();
    let p = pc.phone();
    let id = pc.id("Été");
    let odd = [json!(null), json!(true), json!(-1), json!(1e308), json!(u64::MAX), json!(2.5), json!("é".repeat(50)), json!("../../x"), json!("\0"), json!([]), json!([[]]), json!({}), json!(id), json!([id, id, -5, 99999])];
    let ranges = ["bytes=0-", "bytes=-1", "bytes=-0", "bytes=5-2", "bytes=99999999999-", "bytes=0-18446744073709551615", "bytes=18446744073709551615-", "bytes=a-b", "octets=1-2", "bytes=0-0,5-9", "bytes=--5", "bytes=-"];
    let (sound, far) = (format!("/audio/{id}.flac"), format!("/{}", "x".repeat(3000)));
    let paths = ["/", "/bibliotheque", "/relier", "/web", "/commande/set_favorite", "/commande/%00", &sound, "/audio/-1.mp3", "/audio/99999999999999999999.mp3", "/audio/.", "/pochette/%2e%2e%2fbibliotheque.db", "/pochette/zz", &far, "//"];
    let orders = ["rescan", "scan_status", "set_favorite", "create_playlist", "rename_playlist", "delete_playlist", "set_playlist", "add_to_playlist", "count_play", "remove_folder", "link_add", "update_install"];
    let mut x = 11u64;
    let mut roll = |n: usize| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) as usize % n
    };
    for _ in 0..1500 {
        let args = ["id", "on", "name", "tracks", "path", "url", "proof", "time"].iter().map(|k| (k.to_string(), odd[roll(odd.len())].clone())).collect::<serde_json::Map<_, _>>();
        let (path, range) = (paths[roll(paths.len())], ranges[roll(ranges.len())]);
        match roll(4) {
            0 => p.get(path, &[("Range", range), ("Platine", ["0.4.0", "..", "99999999999999999999"][roll(3)])]),
            1 => p.order(orders[roll(orders.len())], Value::Object(args)),
            2 => send(ureq::post(&format!("{}{path}?a={ID}&t=-1&s=zz", p.base)), Some(Value::Object(args).to_string().as_bytes())),
            _ => send(ureq::request(["GET", "PUT", "DELETE"][roll(3)], &format!("{}{path}?a=%C3%A9&t=99999999999999999999&s=", p.base)).set("Range", range), None),
        };
    }
    assert_eq!(FALLS.load(Relaxed), 0);
    // Et elle répond toujours, avec toute sa musique.
    pc.wait();
    assert_eq!(p.get("/bibliotheque", &[]).json()["tracks"].as_array().unwrap().len(), 3);
}

#[test]
fn survives_a_restart() {
    let pc = Pc::new();
    let p = pc.phone();
    let (port, hello) = (pc.call("phone", json!({}))["port"].clone(), send(ureq::get(&p.base), None).json());
    assert!(hello["platine"].as_str().unwrap().len() == 16 && !hello["name"].as_str().unwrap().is_empty());
    pc.core.stop_phones();
    assert!(ureq::get(&p.base).call().is_err() && !pc.core.serves_phones());
    // Le PC redémarre : mêmes appareils, même port, même identité.
    let again = Core::open(&pc.tmp.path().join("données")).unwrap();
    again.resume_phones().unwrap();
    assert!(again.serves_phones());
    assert_eq!(again.call("phone", &json!({})).unwrap()["port"], port);
    assert_eq!(send(ureq::get(&p.base), None).json()["platine"], hello["platine"]);
    assert_eq!(p.get("/bibliotheque", &[]).status, 200);
    // Fermée exprès, elle le reste.
    again.call("phone_close", &json!({})).unwrap();
    let third = Core::open(&pc.tmp.path().join("données")).unwrap();
    third.resume_phones().unwrap();
    assert!(!third.serves_phones());
}

/// Un autre programme s'installe à cette porte, dès que Platine l'a lâchée.
fn take(door: u16) -> std::net::TcpListener {
    (0..100)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            std::net::TcpListener::bind(("0.0.0.0", door)).ok()
        })
        .expect("la porte ne se libère pas")
}

#[test]
fn another_program_at_the_door() {
    let pc = Pc::new();
    let p = pc.phone();
    let door = pc.call("phone", json!({}))["port"].as_u64().unwrap() as u16;
    pc.core.stop_phones();
    // Il part de lui-même peu après : Platine attend, et retrouve sa place.
    let taken = take(door);
    let leaves = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        drop(taken);
    });
    pc.core.resume_phones().unwrap();
    leaves.join().unwrap();
    assert_eq!(pc.call("phone", json!({}))["port"], door);
    assert_eq!(p.get("/bibliotheque", &[]).status, 200);
    // Il reste : Platine prend une porte voisine, que l'iPhone essaiera aussi.
    pc.core.stop_phones();
    let _taken = take(door);
    pc.core.resume_phones().unwrap();
    let next = pc.call("phone", json!({}))["port"].as_u64().unwrap() as u16;
    assert!(next != door && (4533..4543).contains(&next), "{next}");
    assert_eq!(pc.link()["p"], next.to_string());
}

#[test]
fn finds_what_is_new() {
    let pc = Pc::new();
    let p = pc.phone();
    let count = || p.get("/bibliotheque", &[]).json()["tracks"].as_array().unwrap().len();
    assert_eq!(count(), 3);
    put(&pc.tmp.path().join("Ma musique"), "m4a", "Lierre");
    // Parcouru il y a un instant : il attend son tour, ou qu'on le demande.
    assert_eq!(count(), 3);
    pc.call("rescan", json!({}));
    pc.wait();
    assert_eq!(count(), 4);
}
