//! Les liens YouTube, avec un faux yt-dlp : tout le chemin, du lien collé au morceau dans la bibliothèque.
use coeur::Core;
use lofty::{
    file::{AudioFile, TaggedFileExt},
    tag::Accessor,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

/// Construit par « cargo test », ou par « cargo build --examples », quelque part au-dessus de cet essai.
fn tool() -> PathBuf {
    let (here, name) = (std::env::current_exe().unwrap(), format!("examples/faux_lecteur{}", std::env::consts::EXE_SUFFIX));
    here.ancestors().map(|d| d.join(&name)).find(|f| f.is_file()).expect("il faut d'abord : cargo build -p coeur --examples")
}

struct Pc {
    tmp: tempfile::TempDir,
    core: Arc<Core>,
}
impl Pc {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("Ma musique")).unwrap();
        let core = Core::open(&tmp.path().join("données")).unwrap();
        core.use_link_site(Some(&tool()), "http://x/watch?v=");
        Self { core, tmp }
    }
    fn music(&self) -> PathBuf {
        self.tmp.path().join("Ma musique")
    }
    fn call(&self, name: &str, args: Value) -> Value {
        self.core.call(name, &args).unwrap_or_else(|e| panic!("{name} : {e}"))
    }
    fn refuse(&self, url: &str) -> String {
        self.core.call("link_add", &json!({ "url": url })).unwrap_err().0
    }
    fn with_folder(self) -> Self {
        self.call("add_folder", json!({ "path": self.music() }));
        self
    }
    fn add(&self, video: &str) -> u64 {
        self.call("link_add", json!({ "url": format!("https://youtu.be/{video}") })).as_u64().unwrap()
    }
    fn jobs(&self) -> Vec<Value> {
        self.call("links", json!({}))["jobs"].as_array().unwrap().clone()
    }
    fn job(&self, id: u64) -> Value {
        self.jobs().into_iter().find(|j| j["id"] == id).unwrap_or_default()
    }
    fn until(&self, what: &str, f: impl Fn() -> bool) {
        let start = Instant::now();
        while !f() {
            assert!(start.elapsed() < Duration::from_secs(20), "{what} : {:?}", self.jobs());
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn ended(&self, id: u64) -> Value {
        self.until("la fin", || ["done", "failed"].contains(&self.job(id)["step"].as_str().unwrap_or_default()));
        self.job(id)
    }
    fn track(&self, id: &Value) -> Value {
        self.call("library", json!({}))["tracks"].as_array().unwrap().iter().find(|t| &t["id"] == id).cloned().unwrap_or_default()
    }
}

#[test]
fn a_link_becomes_a_track() {
    let pc = Pc::new().with_folder();
    let s = pc.call("links", json!({}));
    assert_eq!((&s["jobs"], &s["folder"]), (&json!([]), &json!(pc.music().join("YouTube"))));
    let j = pc.ended(pc.add("nouveau0001"));
    assert_eq!((&j["step"], &j["error"], &j["title"], &j["known"]), (&json!("done"), &Value::Null, &json!("Neige d'avril: la suite?"), &json!(false)));
    let t = pc.track(&j["track"]);
    assert_eq!((&t["title"], &t["artist"], &t["kind"], &t["album"]), (&json!("Neige d'avril: la suite?"), &json!("Ana Corail"), &json!("mp3"), &Value::Null));
    assert!((t["duration"].as_f64().unwrap() - 3.0).abs() < 0.1);
    // La pochette est le milieu de la vignette, sans ses bords.
    let p = pc.core.media(&format!("/pochette/{}", t["picture"].as_str().unwrap()), None);
    let i = image::load_from_memory(&p.body).unwrap().into_rgb8();
    assert!(i.width() == 720 && i.height() == 720 && i.get_pixel(3, 300)[2] > 150, "{}x{}", i.width(), i.height());
    // Le fichier se suffit à lui-même, et rien d'autre ne traîne.
    let file = pc.music().join("YouTube").join("Ana Corail - Neige d'avril_ la suite_.mp3");
    let f = lofty::read_from_path(&file).unwrap();
    let tag = f.primary_tag().unwrap();
    assert_eq!((tag.title().as_deref(), tag.comment().as_deref()), (Some("Neige d'avril: la suite?"), Some("https://www.youtube.com/watch?v=nouveau0001")));
    assert!(f.properties().audio_bitrate().is_some_and(|b| (190..=195).contains(&b)));
    assert_eq!(fs::read_dir(pc.music().join("YouTube")).unwrap().count(), 1);
    assert!(!pc.tmp.path().join("données/liens").exists());
    // Le même lien ne fait pas un deuxième morceau, même après un redémarrage.
    let again = pc.ended(pc.add("nouveau0001"));
    assert_eq!((&again["known"], &again["track"]), (&json!(true), &j["track"]));
    // Le fichier effacé par la personne : elle a le droit de le redemander.
    fs::remove_file(&file).unwrap();
    let back = pc.ended(pc.add("nouveau0001"));
    assert!(back["known"] == false && back["track"].is_i64() && file.is_file());
}

#[test]
fn what_youtube_knows_is_used() {
    let pc = Pc::new().with_folder();
    let t = pc.track(&pc.ended(pc.add("connu000001"))["track"]);
    assert_eq!((&t["title"], &t["artist"], &t["album"], &t["year"]), (&json!("Marée basse"), &json!("Nora Velin; Solane"), &json!("Marée basse"), &json!(2024)));
    assert!(pc.music().join("YouTube/Nora Velin, Solane - Marée basse.mp3").is_file());
}

/// YouTube ne dit rien de la vidéo : le morceau a quand même un nom, et se retrouve.
#[test]
fn a_video_without_a_name() {
    let pc = Pc::new().with_folder();
    let t = pc.track(&pc.ended(pc.add("muette00001"))["track"]);
    assert_eq!((&t["title"], &t["artist"]), (&json!("Vidéo muette00001"), &json!("")));
}

#[test]
fn a_whole_list() {
    let pc = Pc::new().with_folder();
    pc.call("link_add", json!({ "url": "https://www.youtube.com/playlist?list=PLessai_essai" }));
    pc.until("les trois", || pc.jobs().len() == 3 && pc.jobs().iter().all(|j| j["step"] == "done" || j["step"] == "failed"));
    let all: Vec<(Value, Value)> = pc.jobs().into_iter().map(|j| (j["title"].clone(), j["step"].clone())).collect();
    assert_eq!(all, [(json!("Mars en été"), json!("done")), (json!("Piscine vide"), json!("done")), (json!("[Private video]"), json!("failed"))]);
    assert!(pc.jobs()[2]["error"].as_str().unwrap().contains("privée"));
    assert!(!pc.core.is_adding());
}

/// YouTube se fâche au milieu d'une longue liste : on s'arrête là, on le dit une fois, et le même lien reprend la suite.
#[test]
fn a_list_that_youtube_slows_down() {
    let pc = Pc::new().with_folder();
    let list = json!({ "url": "https://www.youtube.com/playlist?list=PLlongue_longue" });
    for known in [false, true] {
        let before = pc.jobs().len();
        pc.call("link_add", list.clone());
        pc.until("les quatre", || pc.jobs().len() == before + 4 && !pc.core.is_adding());
        let jobs = pc.jobs()[before..].to_vec();
        assert_eq!(jobs.iter().map(|j| j["step"].as_str().unwrap()).collect::<Vec<_>>(), ["done", "done", "failed", "failed"]);
        assert!(jobs.iter().all(|j| j["list"] == jobs[0]["list"] && j["list"].is_u64()));
        assert_eq!((&jobs[0]["known"], &jobs[1]["known"]), (&json!(known), &json!(known)));
        let why = jobs[2]["error"].as_str().unwrap();
        assert!(why.contains("trop de choses") && why.contains("reprendra"), "{why}");
        assert_eq!((&jobs[2]["halt"], &jobs[3]["halt"], &jobs[3]["error"]), (&json!(true), &json!(false), &Value::Null), "le quatrième n'a même pas essayé");
    }
    assert_eq!(fs::read_dir(pc.music().join("YouTube")).unwrap().count(), 2);
    let j = pc.ended(pc.call("link_add", json!({ "url": "https://www.youtube.com/playlist?list=PLperdue_perdue" })).as_u64().unwrap());
    assert_eq!(j["error"], "Cette liste n'existe plus, ou elle est privée.");
}

/// Un lien seul n'attend pas derrière une liste entière, et l'on peut tout arrêter d'un coup.
#[test]
fn one_link_goes_first() {
    let pc = Pc::new().with_folder();
    let slow = pc.add("lent0000001");
    pc.call("link_add", json!({ "url": "https://www.youtube.com/playlist?list=PLessai_essai" }));
    let single = pc.add("lent0000002");
    pc.until("il arrive", || pc.job(slow)["step"] == "coming");
    pc.call("link_stop", json!({ "id": slow }));
    // La liste s'ouvre, puis le lien seul passe devant ses trois sons.
    pc.until("le lien seul", || pc.job(single)["step"] == "coming");
    let waiting = |step: &str| pc.jobs().iter().filter(|j| j["list"].is_u64() && j["step"] == step).count();
    assert_eq!(waiting("waiting"), 3);
    pc.call("link_stop", json!({}));
    pc.until("plus rien", || !pc.core.is_adding());
    assert_eq!(waiting("failed"), 3);
    assert!(pc.jobs().iter().all(|j| j["step"] == "failed" && j["error"].is_null()), "{:?}", pc.jobs());
    assert!(!pc.music().join("YouTube").exists());
}

/// Rangé ailleurs, et renommé : la même liste, redonnée plus tard, le reconnaît et ne le reprend pas.
#[test]
fn follows_a_moved_file() {
    let pc = Pc::new().with_folder();
    let list = json!({ "url": "https://www.youtube.com/playlist?list=PLessai_essai" });
    let run = |n: usize| {
        pc.call("link_add", list.clone());
        pc.until("les trois", || pc.jobs().len() == n && !pc.core.is_adding());
        pc.jobs()[n - 3..].to_vec()
    };
    let first = run(3);
    let (old, new) = (pc.music().join("YouTube/Solane - Mars en été.mp3"), pc.music().join("Solane"));
    fs::create_dir(&new).unwrap();
    fs::rename(&old, new.join("01 Mars.mp3")).unwrap();
    pc.call("rescan", json!({}));
    pc.until("la lecture du dossier", || pc.call("scan_status", json!({}))["running"] == false);
    let again = run(6);
    assert_eq!([&again[0]["known"], &again[1]["known"]], [&json!(true), &json!(true)]);
    assert_eq!([&again[0]["track"], &again[1]["track"]], [&first[0]["track"], &first[1]["track"]]);
    assert!(!old.exists() && fs::read_dir(pc.music().join("YouTube")).unwrap().count() == 1, "rien n'est revenu en double");
    // Effacé pour de bon : là, il revient.
    fs::remove_file(new.join("01 Mars.mp3")).unwrap();
    assert_eq!((&run(9)[0]["known"], old.exists()), (&json!(false), true));
}

/// Le dossier d'avant n'est plus dans Platine : son fichier est encore sur le disque, mais le morceau n'est plus là. Il revient.
#[test]
fn a_folder_that_was_removed() {
    let pc = Pc::new().with_folder();
    assert_eq!(pc.ended(pc.add("nouveau0001"))["step"], "done");
    pc.call("remove_folder", json!({ "path": pc.music() }));
    let other = pc.tmp.path().join("Autre");
    fs::create_dir(&other).unwrap();
    pc.call("add_folder", json!({ "path": other }));
    let j = pc.ended(pc.add("nouveau0001"));
    assert!(j["known"] == false && j["track"].is_i64(), "{j}");
    assert_eq!((fs::read_dir(other.join("YouTube")).unwrap().count(), fs::read_dir(pc.music().join("YouTube")).unwrap().count()), (1, 1));
}

#[test]
fn says_what_goes_wrong() {
    let pc = Pc::new();
    assert!(pc.refuse("https://youtu.be/nouveau0001").contains("dossier de musique"));
    let pc = pc.with_folder();
    for bad in ["bonjour", "https://exemple.fr/watch?v=nouveau0001", "--exec calc", ""] {
        assert!(pc.refuse(bad).contains("lien"), "{bad}");
    }
    for (video, word) in [("privee00001", "privée"), ("direct00001", "directs"), ("casse000001", "Unable to extract player response")] {
        let j = pc.ended(pc.add(video));
        assert!(j["step"] == "failed" && j["error"].as_str().unwrap().contains(word), "{j}");
    }
    assert!(!pc.music().join("YouTube").exists());
}

#[test]
fn stops_when_asked() {
    let pc = Pc::new().with_folder();
    let (slow, next, last) = (pc.add("lent0000001"), pc.add("nouveau0001"), pc.add("nouveau0002"));
    pc.until("il arrive", || pc.job(slow)["step"] == "coming" && pc.job(slow)["part"].as_f64() > Some(0.02));
    assert!(pc.core.is_adding() && pc.job(next)["step"] == "waiting");
    pc.call("link_stop", json!({ "id": last }));
    let t = Instant::now();
    pc.call("link_stop", json!({ "id": slow }));
    let j = pc.ended(slow);
    assert!(j["step"] == "failed" && j["error"].is_null() && t.elapsed() < Duration::from_secs(3), "{j}");
    assert_eq!((&pc.ended(next)["step"], &pc.job(last)["step"]), (&json!("done"), &json!("failed")));
    pc.until("plus rien", || !pc.core.is_adding());
}
