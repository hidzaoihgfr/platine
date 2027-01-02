//! De vrais fichiers, un vrai dossier, et tout ce qui peut lui arriver.
use coeur::Core;
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    tag::{Accessor, ItemKey, Tag},
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

fn sound(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sons").join(name)
}

struct Home {
    _tmp: tempfile::TempDir,
    music: PathBuf,
    data: PathBuf,
    core: Arc<Core>,
}

impl Home {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let (music, data) = (tmp.path().join("Ma musique"), tmp.path().join("données"));
        fs::create_dir(&music).unwrap();
        Self { core: Core::open(&data).unwrap(), _tmp: tmp, music, data }
    }
    /// Copie un des sons d'essai dans le dossier de musique.
    fn put(&self, from: &str, to: &str) -> PathBuf {
        let to = self.music.join(to);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(sound(from), &to).unwrap();
        to
    }
    fn call(&self, name: &str, args: Value) -> Value {
        self.core.call(name, &args).unwrap_or_else(|e| panic!("{name} : {e}"))
    }
    fn refuse(&self, name: &str, args: Value) -> String {
        self.core.call(name, &args).unwrap_err().0
    }
    fn wait(&self) {
        let start = Instant::now();
        loop {
            let s = self.call("scan_status", json!({}));
            if s["running"] == false {
                assert_eq!(s["error"], Value::Null);
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "le parcours ne finit pas");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn add(&self, folder: &Path) {
        self.call("add_folder", json!({ "path": folder }));
        self.wait();
    }
    fn rescan(&self) -> Value {
        self.call("rescan", json!({}));
        self.wait();
        self.library()
    }
    fn library(&self) -> Value {
        self.call("library", json!({}))
    }
}

fn titles(library: &Value) -> Vec<String> {
    let mut t: Vec<String> = library["tracks"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap().to_string()).collect();
    t.sort();
    t
}
fn find<'a>(library: &'a Value, title: &str) -> &'a Value {
    library["tracks"].as_array().unwrap().iter().find(|t| t["title"] == title).unwrap_or_else(|| panic!("« {title} » est absent de {:?}", titles(library)))
}
/// Réécrit les étiquettes d'un fichier, comme le ferait un autre logiciel.
fn retag(file: &Path, edit: impl Fn(&mut Tag)) {
    let mut f = lofty::read_from_path(file).unwrap();
    if f.primary_tag().is_none() {
        f.insert_tag(Tag::new(f.primary_tag_type()));
    }
    edit(f.primary_tag_mut().unwrap());
    f.save_to_path(file, WriteOptions::default()).unwrap();
}

#[test]
fn every_format() {
    let h = Home::new();
    for kind in ["mp3", "flac", "ogg", "opus", "m4a", "wav"] {
        h.put(&format!("son.{kind}"), &format!("{kind}/fichier.{kind}"));
    }
    h.put("son.aac", "Nora Velin - Brut.aac");
    h.add(&h.music);
    let l = h.library();
    let all = l["tracks"].as_array().unwrap();
    assert_eq!(all.len(), 7, "{:?}", titles(&l));
    for t in all.iter().filter(|t| t["title"] != "Brut") {
        assert_eq!((t["title"].as_str(), t["artist"].as_str()), (Some("Sel et lumière"), Some("Nora Velin")), "{t}");
        assert_eq!((t["album"].as_str(), t["track"].as_u64(), t["year"].as_u64()), (Some("Marée haute"), Some(2), Some(2021)), "{t}");
        assert!((t["duration"].as_f64().unwrap() - 2.0).abs() < 0.2, "{t}");
    }
    assert_eq!(all.iter().filter(|t| t["picture"].is_string()).count(), 3, "mp3, flac et m4a portent une pochette");
    assert_eq!(find(&l, "Brut")["artist"], "Nora Velin");
}

#[test]
fn what_is_left_aside() {
    let h = Home::new();
    h.put("alac.m4a", "apple.m4a");
    h.put("son.wma", "vieux.wma");
    h.put("bruit.wav", "clic.wav");
    h.put("nu.opus", "Ana Corail - Serre chaude.opus");
    fs::write(h.music.join("vide.mp3"), "").unwrap();
    fs::write(h.music.join("notes.txt"), "pas de la musique").unwrap();
    fs::write(h.music.join("._fantome.mp3"), vec![0; 50_000]).unwrap();
    // Un grand fichier aux étiquettes illisibles : le lecteur jugera.
    fs::write(h.music.join("Mystère - Abîmé.mp3"), vec![7; 60_000]).unwrap();
    h.add(&h.music);
    let l = h.library();
    assert_eq!(titles(&l), ["Abîmé", "Serre chaude"]);
    assert_eq!(find(&l, "Serre chaude")["artist"], "Ana Corail");
    assert_eq!(l["aside"], json!({ "unreadable": 1, "format": 2, "noise": 1, "cloud": 0 }));
    // Connus, donc pas relus à chaque fois.
    h.rescan();
    assert_eq!(h.call("scan_status", json!({}))["total"], 0);
}

#[test]
fn odd_names() {
    let h = Home::new();
    let odd = ["$uicideboy$/…And Justice/50 % #1 & +.mp3", "...And Justice for All/été 🎵.mp3", ".38 Special/a'b.mp3", "日本語/曲.mp3"];
    for (i, n) in odd.iter().enumerate() {
        retag(&h.put("son.mp3", n), |t| t.set_title(format!("titre {i}")));
    }
    h.add(&h.music);
    let l = h.library();
    assert_eq!(titles(&l), ["titre 0", "titre 1", "titre 2", "titre 3"]);
    for t in l["tracks"].as_array().unwrap() {
        let r = h.core.media(&format!("/audio/{}", t["id"]), Some("bytes=0-"));
        assert_eq!(r.status, 206);
    }
}

#[test]
fn pictures() {
    let h = Home::new();
    for n in ["Un/a.ogg", "Un/b.ogg", "Deux/c.ogg"] {
        retag(&h.put("son.ogg", n), |t| t.set_title(n.into()));
    }
    h.put("son.mp3", "Trois/d.mp3");
    h.add(&h.music);
    assert!(find(&h.library(), "Un/a.ogg")["picture"].is_null());
    // Une pochette ajoutée après coup dans le dossier, sans toucher aux morceaux.
    let image = lofty::read_from_path(sound("son.mp3")).unwrap().primary_tag().unwrap().pictures()[0].data().to_vec();
    fs::write(h.music.join("Un/cover.jpg"), &image).unwrap();
    let l = h.rescan();
    let p = |t: &str| find(&l, t)["picture"].clone();
    assert!(p("Un/a.ogg").is_string() && p("Un/a.ogg") == p("Un/b.ogg") && p("Deux/c.ogg").is_null());
    assert_eq!(p("Sel et lumière"), p("Un/a.ogg"), "la même image n'est rangée qu'une fois");
    for end in ["", "-p"] {
        let r = h.core.media(&format!("/pochette/{}{end}", p("Un/a.ogg").as_str().unwrap()), None);
        assert!(r.status == 200 && r.body.starts_with(&[0xff, 0xd8]), "une image JPEG");
    }
    assert_eq!(fs::read_dir(h.data.join("pochettes")).unwrap().count(), 2);
}

#[test]
fn files_that_change() {
    let h = Home::new();
    let a = h.put("son.mp3", "a.mp3");
    let b = h.put("son.ogg", "b.ogg");
    retag(&a, |t| t.set_title("A".into()));
    retag(&b, |t| t.set_title("B".into()));
    h.add(&h.music);
    let l = h.library();
    let (ia, ib) = (find(&l, "A")["id"].clone(), find(&l, "B")["id"].clone());
    h.call("set_favorite", json!({ "id": ia, "on": true }));
    h.call("count_play", json!({ "id": ia }));
    let list = h.call("create_playlist", json!({ "name": "  Soirée   calme ", "tracks": [ib, ia, ib] }));

    // Corrigé dans un autre logiciel : le même morceau, avec son nouveau titre.
    std::thread::sleep(Duration::from_millis(20));
    retag(&a, |t| {
        t.set_title("A, corrigé".into());
        t.insert_text(ItemKey::TrackArtist, "Un autre".into());
    });
    let l = h.rescan();
    assert_eq!((&find(&l, "A, corrigé")["id"], &find(&l, "A, corrigé")["artist"]), (&ia, &json!("Un autre")));

    // Renommé et changé de dossier : il garde favori, écoutes et playlists.
    fs::create_dir(h.music.join("Rangé")).unwrap();
    fs::rename(&a, h.music.join("Rangé/01 tout neuf.mp3")).unwrap();
    let l = h.rescan();
    let t = find(&l, "A, corrigé");
    assert!(t["id"] == ia && t["favorite"].is_i64() && t["plays"] == 1, "{t}");
    assert_eq!(l["playlists"][0], json!({ "id": list, "name": "Soirée calme", "created": l["playlists"][0]["created"], "tracks": [ib, ia, ib] }));

    // Parti, puis revenu.
    let away = h.data.join("b.ogg");
    fs::rename(&b, &away).unwrap();
    let l = h.rescan();
    assert_eq!(titles(&l), ["A, corrigé"]);
    assert_eq!(l["playlists"][0]["tracks"], json!([ia]));
    // Pendant son absence, la playlist change : il n'en est pas retiré pour autant.
    h.call("set_playlist", json!({ "id": list, "tracks": [ia, ia] }));
    fs::rename(&away, &b).unwrap();
    assert_eq!(h.rescan()["playlists"][0]["tracks"], json!([ia, ia, ib, ib]));
}

#[test]
fn renamed_without_tags() {
    let h = Home::new();
    // Deux morceaux sans étiquettes : leur titre vient du nom du fichier, qui va changer.
    let (a, b) = (h.put("nu.opus", "Brouillon.opus"), h.put("son.aac", "Autre.aac"));
    h.add(&h.music);
    let l = h.library();
    let (ia, ib) = (find(&l, "Brouillon")["id"].clone(), find(&l, "Autre")["id"].clone());
    fs::rename(&a, h.music.join("Ana Corail - Serre chaude.opus")).unwrap();
    fs::rename(&b, h.music.join("Ana Corail - Rosée.aac")).unwrap();
    let l = h.rescan();
    assert_eq!((&find(&l, "Serre chaude")["id"], &find(&l, "Rosée")["id"]), (&ia, &ib));
    assert_eq!(titles(&l).len(), 2);
}

#[test]
fn folders_come_and_go() {
    let h = Home::new();
    retag(&h.put("son.mp3", "Albums/a.mp3"), |t| t.set_title("A".into()));
    retag(&h.put("son.ogg", "Divers/b.ogg"), |t| t.set_title("B".into()));
    let albums = h.music.join("Albums");
    h.add(&albums);
    let id = find(&h.library(), "A")["id"].clone();
    h.call("set_favorite", json!({ "id": id, "on": true }));

    assert_eq!(h.refuse("add_folder", json!({ "path": albums })), "Ce dossier est déjà dans ta bibliothèque.");
    assert_eq!(h.refuse("add_folder", json!({ "path": h.music.join("nulle part") })), "Ce dossier est introuvable.");
    assert_eq!(h.refuse("add_folder", json!({ "path": "Albums" })), "Ce dossier est introuvable.");
    assert!(h.refuse("add_folder", json!({ "path": albums.join("a.mp3") })).contains("fichier"));
    fs::create_dir(albums.join("Dedans")).unwrap();
    assert!(h.refuse("add_folder", json!({ "path": albums.join("Dedans") })).contains("déjà compris dans"));

    // Le dossier du dessus remplace celui du dessous, sans rien perdre.
    h.add(&h.music);
    let l = h.library();
    assert_eq!((titles(&l), l["folders"].as_array().unwrap().len()), (vec!["A".to_string(), "B".into()], 1));
    assert!(find(&l, "A")["id"] == id && find(&l, "A")["favorite"].is_i64());
    assert_eq!(l["folders"][0]["tracks"], 2);

    // Disque débranché : les morceaux restent, le dossier est signalé.
    let elsewhere = h.data.join("débranché");
    fs::rename(&h.music, &elsewhere).unwrap();
    let l = h.rescan();
    assert_eq!((titles(&l).len(), &l["folders"][0]["present"]), (2, &json!(false)));
    assert_eq!(h.call("is_there", json!({ "id": id })), false);
    assert_eq!(h.core.media(&format!("/audio/{id}"), Some("bytes=0-")).status, 404);
    fs::rename(&elsewhere, &h.music).unwrap();
    assert_eq!(h.rescan()["folders"][0]["present"], true);
    assert_eq!(h.call("is_there", json!({ "id": id })), true);

    // Retiré puis remis : le favori est toujours là.
    h.call("remove_folder", json!({ "path": h.music }));
    let l = h.library();
    assert!(titles(&l).is_empty() && l["folders"].as_array().unwrap().is_empty());
    h.add(&h.music);
    let l = h.library();
    assert!(find(&l, "A")["id"] == id && find(&l, "A")["favorite"].is_i64());
}

/// Un morceau aimé, rangé dans une playlist et écouté deux fois. Rend son numéro et celui de la playlist.
fn cherish(h: &Home, title: &str) -> (Value, Value) {
    let id = find(&h.library(), title)["id"].clone();
    h.call("set_favorite", json!({ "id": id, "on": true }));
    h.call("count_play", json!({ "id": id }));
    h.call("count_play", json!({ "id": id }));
    let list = h.call("create_playlist", json!({ "name": "Route", "tracks": [id] }));
    (id, list)
}

/// Le dossier change de nom, ou le disque de lettre. On ajoute le nouveau sans penser à retirer l'ancien.
#[test]
fn a_moved_folder_keeps_everything() {
    let h = Home::new();
    for n in ["A", "B"] {
        retag(&h.put("son.mp3", &format!("{n}.mp3")), |t| t.set_title(n.into()));
    }
    h.add(&h.music);
    let (id, list) = cherish(&h, "A");
    let moved = h.music.with_file_name("Ma musique d'avant");
    fs::rename(&h.music, &moved).unwrap();
    h.add(&moved);
    let l = h.library();
    assert_eq!(titles(&l), ["A", "B"], "rien en double");
    let a = find(&l, "A");
    assert!(a["id"] == id && a["favorite"].is_i64() && a["plays"] == 2, "{a}");
    assert_eq!((&l["playlists"][0]["id"], &l["playlists"][0]["tracks"]), (&list, &json!([id])));
    assert_eq!(h.call("is_there", json!({ "id": id })), true);
    let f = l["folders"].as_array().unwrap();
    assert_eq!((&f[0]["present"], &f[0]["tracks"], &f[1]["present"], &f[1]["tracks"]), (&json!(false), &json!(0), &json!(true), &json!(2)));
}

/// On recopie sa musique sur un autre disque, on ajoute le nouveau dossier, puis on se défait de l'ancien.
#[test]
fn a_copied_folder_inherits_everything() {
    for forgets in [true, false] {
        let h = Home::new();
        for n in ["A", "B"] {
            retag(&h.put("son.mp3", &format!("{n}.mp3")), |t| t.set_title(n.into()));
        }
        h.add(&h.music);
        let (old, list) = cherish(&h, "A");
        let copy = h.music.with_file_name("Nouveau disque");
        fs::create_dir(&copy).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        for n in ["A.mp3", "B.mp3"] {
            fs::write(copy.join(n), fs::read(h.music.join(n)).unwrap()).unwrap();
        }
        h.add(&copy);
        assert_eq!(titles(&h.library()), ["A", "A", "B", "B"]);
        if forgets {
            h.call("remove_folder", json!({ "path": h.music }));
        } else {
            for n in ["A.mp3", "B.mp3"] {
                fs::remove_file(h.music.join(n)).unwrap();
            }
            h.rescan();
        }
        let l = h.library();
        assert_eq!(titles(&l), ["A", "B"]);
        let a = find(&l, "A");
        assert!(a["id"] != old && a["favorite"].is_i64() && a["plays"] == 2 && a["played"].is_i64(), "{a}");
        assert_eq!((&l["playlists"][0]["id"], &l["playlists"][0]["tracks"]), (&list, &json!([a["id"]])));
        assert!(find(&l, "B")["favorite"].is_null());
    }
}

/// Un outil de nettoyage a vidé le dossier des pochettes : elles reviennent au parcours suivant.
#[test]
fn erased_pictures_come_back() {
    let h = Home::new();
    h.put("son.mp3", "a.mp3");
    h.add(&h.music);
    let p = find(&h.library(), "Sel et lumière")["picture"].as_str().unwrap().to_string();
    for end in ["", "-p"] {
        fs::remove_file(h.data.join(format!("pochettes/{p}{end}.jpg"))).unwrap();
        assert_eq!(find(&h.rescan(), "Sel et lumière")["picture"], json!(p));
        for end in ["", "-p"] {
            assert_eq!(h.core.media(&format!("/pochette/{p}{end}"), None).status, 200);
        }
    }
}

/// Le même dossier, atteint par un autre chemin : il ne doit pas entrer deux fois.
#[test]
fn one_folder_two_paths() {
    let h = Home::new();
    h.put("son.mp3", "Albums/a.mp3");
    h.add(&h.music);
    let link = h.data.join("raccourci");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&h.music, &link).unwrap();
    // Sous Windows, une jonction : elle ne demande aucun droit particulier.
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&h.music).output().unwrap().status.success());
    assert_eq!(h.refuse("add_folder", json!({ "path": link })), "Ce dossier est déjà dans ta bibliothèque.");
    assert!(h.refuse("add_folder", json!({ "path": link.join("Albums") })).contains("déjà compris dans"));
    if cfg!(windows) {
        assert!(h.refuse("add_folder", json!({ "path": h.music.to_string_lossy().to_uppercase() })).contains("déjà dans"));
    }
    assert_eq!(h.library()["tracks"].as_array().unwrap().len(), 1);
}

#[test]
fn osu_songs() {
    let h = Home::new();
    let dir = "Songs/123 Solane - Juillet";
    h.put("nu.opus", &format!("{dir}/Audio.opus"));
    for n in 0..30 {
        h.put("bruit.wav", &format!("{dir}/soft-hitclap{n}.wav"));
    }
    h.put("son.mp3", &format!("{dir}/effet.mp3"));
    let image = lofty::read_from_path(sound("son.mp3")).unwrap().primary_tag().unwrap().pictures()[0].data().to_vec();
    fs::write(h.music.join(dir).join("fond.jpg"), image).unwrap();
    for level in ["Facile", "Expert"] {
        fs::write(h.music.join(dir).join(format!("Solane - Juillet [{level}].osu")), "[General]\nAudioFilename: audio.opus\n[Metadata]\nTitle:Juillet encore\nArtist:Solane\n[Events]\n0,0,\"fond.jpg\",0,0\n").unwrap();
    }
    h.add(&h.music);
    let l = h.library();
    assert_eq!(titles(&l), ["Juillet encore"]);
    let t = find(&l, "Juillet encore");
    assert!(t["artist"] == "Solane" && t["picture"].is_string() && t["album"].is_null(), "{t}");
    assert_eq!(l["aside"]["noise"], 0);
}

#[test]
fn playlists() {
    let h = Home::new();
    for n in ["A", "B", "C"] {
        retag(&h.put("son.mp3", &format!("{n}.mp3")), |t| t.set_title(n.into()));
    }
    h.add(&h.music);
    let l = h.library();
    let id = |t: &str| find(&l, t)["id"].clone();
    let list = h.call("create_playlist", json!({ "name": "Route", "tracks": [] }));
    h.call("add_to_playlist", json!({ "id": list, "tracks": [id("C"), id("A")] }));
    h.call("add_to_playlist", json!({ "id": list, "tracks": [id("B"), 9999] }));
    h.call("rename_playlist", json!({ "id": list, "name": "Route de nuit" }));
    let p = &h.library()["playlists"][0];
    assert_eq!((&p["name"], &p["tracks"]), (&json!("Route de nuit"), &json!([id("C"), id("A"), id("B")])));
    assert_eq!(h.refuse("create_playlist", json!({ "name": "  ", "tracks": [] })), "Donne un nom à ta playlist.");
    assert_eq!(h.refuse("create_playlist", json!({ "name": "x".repeat(101), "tracks": [] })), "Ce nom est trop long.");
    h.call("delete_playlist", json!({ "id": list }));
    assert_eq!(h.library()["playlists"], json!([]));
    assert_eq!(h.refuse("rename_playlist", json!({ "id": list, "name": "x" })), "Cette playlist n'existe plus.");
    assert_eq!(h.refuse("set_playlist", json!({ "id": list, "tracks": [] })), "Cette playlist n'existe plus.");
    assert!(h.refuse("set_favorite", json!({ "id": "non" })).contains("id"));
    assert!(h.refuse("format_c", json!({})).contains("inconnue"));
}

#[test]
fn notes_survive_a_restart() {
    let h = Home::new();
    assert_eq!(h.call("get_note", json!({ "key": "lecteur" })), Value::Null);
    let note = json!({ "queue": [1, 2], "volume": 0.4, "nom": "été" });
    h.call("set_note", json!({ "key": "lecteur", "value": note }));
    let again = Core::open(&h.data).unwrap();
    assert_eq!(again.call("get_note", &json!({ "key": "lecteur" })).unwrap(), note);
}

#[test]
fn a_track_in_pieces() {
    let h = Home::new();
    let file = h.put("son.mp3", "long.mp3");
    // Assez long pour demander plusieurs bouts.
    let mut bytes = fs::read(&file).unwrap();
    bytes.extend((0..2_600_000u32).map(|i| (i * 31 >> 3) as u8));
    fs::write(&file, &bytes).unwrap();
    h.add(&h.music);
    let url = format!("/audio/{}", h.library()["tracks"][0]["id"]);
    let header = |r: &coeur::Reply, n: &str| r.headers.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone()).unwrap_or_default();
    let (mut got, mut pieces) = (vec![], 0);
    while got.len() < bytes.len() {
        let r = h.core.media(&url, Some(&format!("bytes={}-", got.len())));
        assert_eq!(r.status, 206);
        assert_eq!(header(&r, "Content-Range"), format!("bytes {}-{}/{}", got.len(), got.len() + r.body.len() - 1, bytes.len()));
        got.extend(r.body);
        pieces += 1;
    }
    assert!(got == bytes && pieces == 3, "{pieces} bouts");
    assert_eq!(h.core.media(&url, None).body.len(), bytes.len());
    assert_eq!(h.core.media(&url, Some("bytes=99999999-")).status, 416);
    for bad in ["/audio/0", "/audio/abc", "/audio/../bibliotheque.db", "/pochette/../bibliotheque.db", "/", ""] {
        assert_eq!(h.core.media(bad, None).status, 404, "{bad}");
    }
}

#[test]
fn removed_while_reading() {
    let h = Home::new();
    for i in 0..300 {
        h.put("son.ogg", &format!("{i}.ogg"));
    }
    h.call("add_folder", json!({ "path": h.music }));
    std::thread::sleep(Duration::from_millis(15));
    h.call("remove_folder", json!({ "path": h.music }));
    h.wait();
    assert!(titles(&h.library()).is_empty());
}
