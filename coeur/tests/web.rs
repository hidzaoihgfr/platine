//! La musique en ligne, chez un faux Backblaze qui refuse tout ce que le vrai refuserait.
#[path = "../examples/hebergeur.rs"]
mod hebergeur;

use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, KeyInit};
use coeur::Core;
use hebergeur::{Host, ID, SECRET};
use hmac::{Hmac, Mac};
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    picture::{MimeType, Picture, PictureType},
    tag::{Accessor, Tag},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Un morceau, avec son titre et une pochette d'une couleur donnée.
fn put(music: &Path, title: &str, color: u8) -> PathBuf {
    let to = music.join(format!("{title}.mp3"));
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sons/son.mp3"), &to).unwrap();
    let mut image = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(300, 300, image::Rgb([color, 90, 140])).write_to(&mut image, image::ImageFormat::Jpeg).unwrap();
    let mut f = lofty::read_from_path(&to).unwrap();
    let mut t = Tag::new(f.primary_tag_type());
    t.set_title(title.into());
    t.set_artist("Nora Velin".into());
    t.push_picture(Picture::unchecked(image.into_inner()).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build());
    f.clear();
    f.insert_tag(t);
    f.save_to_path(&to, WriteOptions::default()).unwrap();
    to
}

struct Pc {
    tmp: tempfile::TempDir,
    core: Arc<Core>,
    host: Host,
}
impl Pc {
    fn new(titles: &[&str]) -> Self {
        Self::with(titles, 9_800_000_000)
    }
    /// `room` : la place offerte, en octets.
    fn with(titles: &[&str], room: u64) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("Musique")).unwrap();
        for (i, t) in titles.iter().enumerate() {
            put(&tmp.path().join("Musique"), t, i as u8 * 20);
        }
        let host = Host::start(0);
        let core = Core::open(&tmp.path().join("données")).unwrap();
        core.use_host(&host.url, room);
        let pc = Self { core, host, tmp };
        pc.call("add_folder", json!({ "path": pc.music() }));
        pc.scanned();
        pc
    }
    fn music(&self) -> PathBuf {
        self.tmp.path().join("Musique")
    }
    fn call(&self, name: &str, args: Value) -> Value {
        self.core.call(name, &args).unwrap_or_else(|e| panic!("{name} : {e}"))
    }
    fn link(&self) {
        self.call("web_link", json!({ "id": ID, "secret": SECRET }));
    }
    fn web(&self) -> Value {
        self.call("web", json!({}))
    }
    fn until(&self, what: &str, test: impl Fn() -> bool) {
        let start = Instant::now();
        while !test() {
            assert!(start.elapsed() < Duration::from_secs(30), "{what} : {}", self.web());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn scanned(&self) {
        self.until("le parcours", || self.call("scan_status", json!({}))["running"] == false);
    }
    fn online(&self, n: usize) {
        self.until(&format!("{n} morceaux en ligne"), || {
            let w = self.web();
            w["done"] == n && w["total"] == n && w["sending"] == false
        });
    }
    fn track(&self, title: &str) -> Value {
        self.call("library", json!({}))["tracks"].as_array().unwrap().iter().find(|t| t["title"] == title).cloned().unwrap_or_else(|| panic!("« {title} » manque"))
    }
    fn songs(&self) -> Vec<String> {
        self.host.state().names().into_iter().filter(|n| n.starts_with("morceaux/")).collect()
    }
    /// La bibliothèque en ligne, telle que l'iPhone la lit.
    fn shared(&self) -> Value {
        let s = self.host.state();
        let b = s.buckets.values().next().unwrap().files["bibliotheque"].last().unwrap().body.clone().unwrap();
        let mut text = String::new();
        flate2::read::DeflateDecoder::new(&b[..]).read_to_string(&mut text).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

#[test]
fn everything_goes_online_and_stays_in_step() {
    let pc = Pc::new(&["Ocre", "Lierre", "Rosée"]);
    assert_eq!((pc.web()["on"].clone(), pc.core.stays()), (json!(false), false));
    pc.link();
    assert!(pc.core.stays());
    pc.online(3);
    {
        let s = pc.host.state();
        let (name, b) = s.buckets.iter().next().unwrap();
        // Un espace privé, à son nom, où rien ne s'accumule.
        assert!(name.starts_with("platine-") && name.len() == 24 && !b.public, "{name}");
        assert_eq!(b.rules[0]["daysFromHidingToDeleting"], 1);
        assert_eq!(b.rules[0]["daysFromUploadingToHiding"], Value::Null);
        // La clé du PC n'ouvre que cet espace, et celle de la personne n'a servi qu'à la créer.
        let ours = s.keys.values().find(|k| k.name == "platine-pc").unwrap();
        assert!(ours.bucket.as_deref() == Some(&b.id) && !ours.can.iter().any(|c| c.contains("Keys") || c == "writeBuckets"));
        // Trois morceaux, deux tailles de trois pochettes, et la bibliothèque.
        assert_eq!(s.names().len(), 3 + 6 + 1, "{:?}", s.names());
    }
    // Chaque morceau est là, intact, et la bibliothèque en ligne dit où.
    let l = pc.shared();
    assert_eq!(l["tracks"].as_array().unwrap().len(), 3);
    assert!(l["at"].as_i64().unwrap() > 1_700_000_000_000 && l["web"].is_string());
    for t in l["tracks"].as_array().unwrap() {
        let name = t["web"].as_str().unwrap();
        let there = pc.host.state().buckets.values().next().unwrap().files[name].last().unwrap().clone();
        assert_eq!(there.body.unwrap(), fs::read(pc.music().join(format!("{}.mp3", t["title"].as_str().unwrap()))).unwrap());
        assert_eq!(there.kind, "audio/mpeg");
        assert!(pc.host.state().names().contains(&format!("pochettes/{}-p.jpg", t["picture"].as_str().unwrap())));
    }
    assert!(!l.to_string().contains("Musique"), "rien ne dit où sont les dossiers du PC");
    assert_eq!(pc.web()["bytes"].as_u64().unwrap(), pc.host.state().size());

    // Un nouveau morceau part tout seul, un morceau supprimé s'en va.
    put(&pc.music(), "Bouture", 200);
    fs::remove_file(pc.music().join("Ocre.mp3")).unwrap();
    pc.call("rescan", json!({}));
    pc.scanned();
    pc.call("web_pause", json!({ "on": true }));
    assert!(!pc.core.stays() && pc.web()["paused"] == true);
    pc.call("web_pause", json!({ "on": false }));
    pc.online(3);
    let gone = pc.songs();
    // Son fichier n'est plus là, mais le dossier oui : peut-être un disque débranché. Il reste en ligne tant qu'il y a de la place.
    assert_eq!(gone.len(), 4);
    pc.until("la bibliothèque suit", || pc.shared()["tracks"].as_array().unwrap().iter().filter(|t| t["web"].is_string()).count() == 3);

    // Un favori change la bibliothèque en ligne, sans rien renvoyer d'autre, et sans laisser l'ancienne.
    let id = pc.track("Lierre")["id"].clone();
    pc.call("set_favorite", json!({ "id": id, "on": true }));
    pc.call("web_pause", json!({ "on": true }));
    pc.host.state().log.clear();
    pc.call("web_pause", json!({ "on": false }));
    pc.until("le favori", || pc.shared()["tracks"].as_array().unwrap().iter().any(|t| t["favorite"].is_i64()));
    pc.online(3);
    let s = pc.host.state();
    assert!(s.log.iter().all(|l| l.contains("bibliotheque")), "{:?}", s.log);
    assert_eq!(s.buckets.values().next().unwrap().files["bibliotheque"].len(), 1);
}

#[test]
fn a_corrected_file_replaces_the_old_one() {
    let pc = Pc::new(&["Ocre"]);
    pc.link();
    pc.online(1);
    let before = pc.songs();
    std::thread::sleep(Duration::from_millis(20));
    let file = put(&pc.music(), "Ocre", 77);
    let mut b = fs::read(&file).unwrap();
    b.extend([0; 500]);
    fs::write(&file, b).unwrap();
    pc.call("rescan", json!({}));
    pc.scanned();
    pc.call("web_pause", json!({ "on": true }));
    pc.call("web_pause", json!({ "on": false }));
    pc.until("le nouveau remplace l'ancien", || pc.songs().len() == 1 && pc.songs() != before);
    pc.online(1);
    pc.until("la bibliothèque le dit", || pc.shared()["tracks"][0]["web"] == pc.songs()[0]);
}

#[test]
fn refuses_what_would_not_work() {
    let pc = Pc::new(&["Ocre"]);
    let say = |id: &str, secret: &str| pc.core.call("web_link", &json!({ "id": id, "secret": secret })).unwrap_err().0;
    assert!(say("", "").contains("Recopie les deux lignes"));
    assert!(say(ID, "K003faux").contains("ne reconnaît pas cette clé"));
    // Une clé qui ne peut que lire, ou limitée à un espace.
    pc.host.state().keys.insert("petite".into(), hebergeur::Access { secret: "s".into(), name: "petite".into(), bucket: None, can: vec!["listBuckets".into(), "readFiles".into()] });
    assert!(say("petite", "s").contains("trop limitée"));
    let all = ["writeBuckets", "listBuckets", "writeFiles", "readFiles", "listFiles", "deleteFiles"].map(String::from).to_vec();
    pc.host.state().keys.insert("ailleurs".into(), hebergeur::Access { secret: "s".into(), name: "ailleurs".into(), bucket: Some("espace9".into()), can: all });
    assert!(say("ailleurs", "s").contains("trop limitée"), "Platine veut son propre espace");
    pc.host.state().down = true;
    assert!(say(ID, SECRET).contains("ne répond pas"));
    assert_eq!(pc.web()["on"], false);
    pc.host.state().down = false;
    // Recopiée avec des espaces et un retour à la ligne : elle marche quand même.
    pc.call("web_link", json!({ "id": format!(" {ID}\n"), "secret": format!("{SECRET} ") }));
    pc.online(1);
}

/// La clé donnée ne peut pas en créer d'autres : elle sert alors à tout, et la musique part quand même.
#[test]
fn a_key_that_makes_no_keys() {
    let pc = Pc::new(&["Ocre"]);
    let all = ["writeBuckets", "listBuckets", "writeFiles", "readFiles", "listFiles", "deleteFiles"].map(String::from).to_vec();
    pc.host.state().keys.insert("moyenne".into(), hebergeur::Access { secret: "s".into(), name: "moyenne".into(), bucket: None, can: all });
    pc.call("web_link", json!({ "id": "moyenne", "secret": "s" }));
    pc.online(1);
    // Un fichier posé là par quelqu'un d'autre n'est jamais touché.
    let stranger = hebergeur::Version { id: "v9999".into(), body: Some(b"photos".to_vec()), kind: String::new() };
    pc.host.state().buckets.values_mut().next().unwrap().files.insert("vacances.zip".into(), vec![stranger]);
    pc.call("web_link", json!({ "id": "moyenne", "secret": "s" }));
    pc.online(1);
    std::thread::sleep(Duration::from_millis(700));
    assert!(pc.host.state().names().contains(&"vacances.zip".to_string()));
    assert_eq!(pc.host.state().keys.len(), 2, "aucune clé de plus");
    assert_eq!(pc.call("web_forget", json!({})), true);
    let s = pc.host.state();
    let erased: Vec<&str> = s.buckets.values().next().unwrap().rules.as_array().unwrap().iter().map(|r| r["fileNamePrefix"].as_str().unwrap()).collect();
    assert_eq!(erased, ["morceaux/", "pochettes/", "bibliotheque"], "le reste n'est pas à Platine");
}

#[test]
fn survives_what_goes_wrong() {
    let pc = Pc::new(&["Ocre", "Lierre", "Rosée", "Bouture"]);
    pc.link();
    pc.until("un premier", || pc.web()["done"].as_u64() > Some(0));
    // Internet s'en va, puis revient.
    pc.host.state().down = true;
    put(&pc.music(), "Serre chaude", 250);
    pc.call("rescan", json!({}));
    pc.scanned();
    pc.call("web_pause", json!({ "on": true }));
    pc.call("web_pause", json!({ "on": false }));
    pc.until("la panne se voit", || pc.web()["error"].as_str().is_some_and(|e| e.contains("ne répond pas")));
    assert!(!pc.core.is_sending());
    pc.host.state().down = false;
    pc.online(5);
    assert_eq!(pc.web()["error"], Value::Null);
    // La place gratuite est pleine plus tôt que prévu.
    let size = pc.host.state().size();
    pc.host.state().cap = Some(size + 10);
    put(&pc.music(), "Apogée", 251);
    pc.call("rescan", json!({}));
    pc.scanned();
    pc.call("web_pause", json!({ "on": true }));
    pc.call("web_pause", json!({ "on": false }));
    pc.until("plus de place", || pc.web()["error"].as_str().is_some_and(|e| e.contains("limite gratuite")));
    pc.host.state().cap = None;
    // Platine se ferme et se rouvre : rien n'est renvoyé, la suite reprend.
    let dir = pc.tmp.path().join("données");
    pc.call("web_pause", json!({ "on": true }));
    pc.call("web_pause", json!({ "on": false }));
    pc.online(6);
    pc.host.state().log.clear();
    let again = Core::open(&dir).unwrap();
    again.use_host(&pc.host.url, 9_800_000_000);
    again.resume_web(Box::new(|| None));
    pc.until("il reprend", || again.call("web", &json!({})).unwrap()["done"] == 6);
    std::thread::sleep(Duration::from_millis(300));
    assert!(pc.host.state().log.iter().all(|l| l.contains("bibliotheque")), "{:?}", pc.host.state().log);
    // La montre de ce PC se met à avancer de deux heures : ce n'est pas la faute de la clé, et l'envoi se remet à l'heure tout seul.
    pc.host.state().late = -7200;
    put(&pc.music(), "Orbite basse", 252);
    pc.call("rescan", json!({}));
    pc.scanned();
    pc.call("web_pause", json!({ "on": true }));
    pc.call("web_pause", json!({ "on": false }));
    pc.until("malgré l'heure", || {
        assert_ne!(pc.web()["refused"], true);
        pc.songs().len() == 7
    });
}

#[test]
fn one_refused_file_does_not_stop_the_others() {
    let pc = Pc::new(&["Ocre", "Lierre", "Rosée"]);
    let bad = format!("morceaux/{}-", pc.track("Lierre")["id"]);
    pc.host.state().odd = Some(bad.clone());
    pc.link();
    pc.online(2);
    assert!(pc.songs().iter().all(|n| !n.starts_with(&bad)) && pc.web()["error"].is_null());
    // Tous refusés : ce n'est plus la faute d'un fichier, et cela se dit.
    pc.call("web_forget", json!({}));
    let all = Pc::new(&["Ocre", "Lierre", "Rosée", "Bouture"]);
    all.host.state().odd = Some("morceaux/".into());
    all.link();
    all.until("le refus se voit", || all.web()["error"].as_str().is_some_and(|e| e.contains("InvalidRequest")));
}

#[test]
fn waits_when_asked() {
    static BUSY: AtomicBool = AtomicBool::new(true);
    let pc = Pc::new(&["Ocre", "Lierre"]);
    pc.core.resume_web(Box::new(|| BUSY.load(Relaxed).then_some("En pause pendant ton jeu.")));
    pc.link();
    pc.until("il attend", || pc.web()["wait"].is_string());
    std::thread::sleep(Duration::from_millis(200));
    assert!(pc.songs().is_empty() && !pc.core.is_sending());
    BUSY.store(false, Relaxed);
    pc.call("web_pause", json!({ "on": true }));
    pc.call("web_pause", json!({ "on": false }));
    pc.online(2);
    assert_eq!(pc.web()["wait"], Value::Null);
}

#[test]
fn favorites_first_when_there_is_no_room() {
    let titles = ["Ocre", "Lierre", "Rosée", "Bouture", "Apogée"];
    // De la place pour deux morceaux, leurs pochettes et la bibliothèque, mais pas pour trois.
    let room = {
        let pc = Pc::new(&["Ocre"]);
        pc.link();
        pc.online(1);
        let size = pc.host.state().size();
        size * 5 / 2
    };
    let pc = Pc::with(&titles, room);
    let online = || {
        let mut t: Vec<String> = pc.call("library", json!({}))["tracks"].as_array().unwrap().iter().filter(|t| t["web"].is_string()).map(|t| t["title"].as_str().unwrap().to_string()).collect();
        t.sort();
        t
    };
    let love = |t: &str, on: bool| pc.call("set_favorite", json!({ "id": pc.track(t)["id"], "on": on }));
    love("Apogée", true);
    pc.call("create_playlist", json!({ "name": "Du soir", "tracks": [pc.track("Rosée")["id"]] }));
    pc.link();
    pc.until("les deux plus importants", || online() == ["Apogée", "Rosée"] && pc.web()["left"] == 3 && pc.web()["sending"] == false);
    assert!(pc.host.state().size() <= room);
    // Un nouveau favori prend la place du moins important, et le reste ne bouge pas.
    love("Ocre", true);
    pc.call("web_pause", json!({ "on": true }));
    pc.call("web_pause", json!({ "on": false }));
    pc.until("le nouveau favori", || online() == ["Apogée", "Ocre"]);
    pc.until("l'ancien est parti", || pc.songs().len() == 2);
    assert!(pc.host.state().size() <= room);
    // Plus favoris, ils restent : rien ne sert de tout renvoyer.
    love("Ocre", false);
    love("Apogée", false);
    pc.call("delete_playlist", json!({ "id": pc.call("library", json!({}))["playlists"][0]["id"] }));
    pc.host.state().log.clear();
    pc.call("web_pause", json!({ "on": true }));
    pc.call("web_pause", json!({ "on": false }));
    pc.until("rien ne bouge", || !pc.host.state().log.is_empty() && pc.web()["sending"] == false);
    assert_eq!(online(), ["Apogée", "Ocre"]);
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
fn mac(key: &[u8], parts: &[&str]) -> Vec<u8> {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).unwrap();
    m.update(parts.join("\n").as_bytes());
    m.finalize().into_bytes().to_vec()
}

#[test]
fn an_iphone_gets_its_own_key_and_loses_it() {
    let pc = Pc::new(&["Ocre"]);
    pc.call("phone_invite", json!({}));
    let p = pc.call("phone", json!({}));
    let (code, port) = (p["invitation"]["code"].as_str().unwrap().replace('-', ""), p["port"].as_u64().unwrap());
    let (base, id) = (format!("http://127.0.0.1:{port}"), "11111111-2222-3333-4444-555555555555");
    let now = || SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs().to_string();
    let t = now();
    ureq::post(&format!("{base}/relier")).send_json(json!({ "id": id, "name": "iPhone", "time": t.parse::<i64>().unwrap(), "proof": hex(&mac(code.as_bytes(), &["relier", id, "iPhone", &t])) })).unwrap();
    let key = mac(code.as_bytes(), &["appareil", id]);
    let ask = |path: &str| {
        let t = now();
        ureq::get(&format!("{base}{path}?a={id}&t={t}&s={}", hex(&mac(&key, &["GET", path, &t, &hex(&Sha256::digest(b""))])))).call()
    };
    // Rien en ligne : rien à donner.
    assert_eq!(ask("/bibliotheque").unwrap().into_json::<Value>().unwrap()["web"], Value::Null);
    assert!(matches!(ask("/web"), Err(ureq::Error::Status(400, _))));
    assert!(matches!(ureq::get(&format!("{base}/web")).call(), Err(ureq::Error::Status(401, _))));
    pc.link();
    pc.online(1);

    let open = || {
        let sealed = ask("/web").unwrap().into_json::<Value>().unwrap()["sealed"].as_str().unwrap().to_string();
        assert!(!sealed.contains(&hex(b"K003")), "le secret ne passe pas en clair");
        let b = unhex(&sealed);
        let c = <ChaCha20Poly1305 as KeyInit>::new(mac(&key, &["web"])[..].into());
        serde_json::from_slice::<Value>(&c.decrypt(b[..12].into(), &b[12..]).unwrap()).unwrap()
    };
    let pass = open();
    assert_eq!(pass["tag"], ask("/bibliotheque").unwrap().into_json::<Value>().unwrap()["web"]);
    assert_eq!((pass["url"].as_str().unwrap(), pass["region"].as_str().unwrap()), (pc.host.url.as_str(), "essai"));
    // Redemandée, c'est la même : pas une clé de plus à chaque fois.
    assert_eq!(open()["id"], pass["id"]);
    {
        let s = pc.host.state();
        let k = &s.keys[pass["id"].as_str().unwrap()];
        assert_eq!((k.name.as_str(), k.secret.as_str()), ("platine-iphone", pass["secret"].as_str().unwrap()));
        assert!(k.bucket.is_some() && k.can.iter().all(|c| c.starts_with("list") || c.starts_with("read")), "{:?}", k.can);
        assert_eq!(s.keys.len(), 3);
    }
    // Retiré du PC, l'iPhone perd aussi la copie en ligne.
    pc.call("phone_forget", json!({ "id": id }));
    pc.until("sa clé est retirée", || !pc.host.state().keys.contains_key(pass["id"].as_str().unwrap()));
    assert!(pc.host.state().keys.values().any(|k| k.name == "platine-pc"));
    pc.call("phone_close", json!({}));
}

#[test]
fn stopping_erases_everything() {
    let pc = Pc::new(&["Ocre", "Lierre"]);
    pc.link();
    pc.online(2);
    // Se relier retrouve ce qui est déjà en ligne, et remplace l'ancienne clé du PC.
    pc.host.state().log.clear();
    pc.link();
    pc.online(2);
    assert!(pc.host.state().log.iter().all(|l| l.contains("liste") || l.contains("bibliotheque")), "{:?}", pc.host.state().log);
    assert_eq!(pc.host.state().keys.values().filter(|k| k.name == "platine-pc").count(), 1);

    pc.host.state().down = true;
    assert!(pc.core.call("web_forget", &json!({})).unwrap_err().0.contains("ne répond pas"));
    assert_eq!(pc.web()["on"], true, "rien n'est oublié tant que rien n'est effacé");
    pc.host.state().down = false;
    assert_eq!(pc.call("web_forget", json!({})), true);
    let s = pc.host.state();
    // Backblaze vide l'espace lui-même, et plus aucune clé de Platine n'ouvre rien.
    assert_eq!(s.buckets.values().next().unwrap().rules[0]["daysFromUploadingToHiding"], 1);
    assert_eq!(s.keys.keys().collect::<Vec<_>>(), [ID]);
    drop(s);
    assert_eq!((pc.web()["on"].clone(), pc.web()["bytes"].clone(), pc.core.stays()), (json!(false), json!(0), false));
    assert!(pc.track("Ocre")["web"].is_null());
    // La clé retirée depuis le site : Platine l'oublie quand même, en disant qu'il n'a rien pu effacer.
    pc.link();
    pc.online(2);
    pc.host.state().keys.clear();
    assert_eq!(pc.call("web_forget", json!({})), false);
    assert_eq!(pc.web()["on"], false);
}

/// Un nouveau PC, ou un Windows réinstallé, sur le même compte : l'ancienne copie prend la place, et personne ne le disait.
#[test]
fn an_old_computer_left_its_copy() {
    let old = Pc::new(&["Ocre", "Lierre", "Marée"]);
    old.link();
    old.online(3);
    let size = |name: &str| {
        let s = old.host.state();
        s.buckets[name].files.values().flatten().filter_map(|v| v.body.as_ref().map(Vec::len)).sum::<usize>() as u64
    };
    let before = old.host.state().buckets.keys().next().unwrap().clone();
    // Deux espaces qui ne sont pas à Platine, malgré leur nom ou ce qu'ils contiennent.
    for name in ["photos-de-vacances", "platine-mes-notes"] {
        let file = hebergeur::Version { id: "v1".into(), body: Some(b"rien a voir".to_vec()), kind: "text/plain".into() };
        old.host.state().buckets.insert(name.into(), hebergeur::Bucket { id: name.into(), files: [("morceaux/plage.jpg".to_string(), vec![file])].into(), ..Default::default() });
    }

    let tmp = tempfile::tempdir().unwrap();
    let music = tmp.path().join("Musique");
    fs::create_dir(&music).unwrap();
    for (i, t) in ["Rosée", "Bouture", "Serre chaude"].iter().enumerate() {
        put(&music, t, 100 + i as u8 * 20);
    }
    let core = Core::open(&tmp.path().join("données")).unwrap();
    let call = |name: &str, args: Value| core.call(name, &args).unwrap();
    let until = |what: &str, f: &dyn Fn(&Value) -> bool| {
        let start = Instant::now();
        loop {
            let w = call("web", json!({}));
            if f(&w) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{what} : {w}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let taken = size(&before);
    core.use_host(&old.host.url, taken * 3 / 2);
    call("add_folder", json!({ "path": music }));
    while call("scan_status", json!({}))["running"] == true {
        std::thread::sleep(Duration::from_millis(10));
    }
    call("web_link", json!({ "id": ID, "secret": SECRET }));
    until("il s'arrête avant la limite, et dit pourquoi", &|w| w["sending"] == false && w["others"] == taken && w["left"].as_u64() > Some(0) && w["done"] == w["total"]);
    call("web_clean", json!({}));
    until("l'ancienne copie est partie", &|w| w["others"] == 0 && w["cleaning"] == false);
    assert_eq!((size(&before), size("photos-de-vacances"), size("platine-mes-notes")), (0, 11, 11));
    // La place rendue sert : au prochain tour, tout est en ligne.
    call("web_pause", json!({ "on": true }));
    call("web_pause", json!({ "on": false }));
    until("toute la musique y est", &|w| w["done"] == 3 && w["left"] == 0);
}
