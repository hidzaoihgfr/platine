//! Des histoires tirées au hasard : dossiers renommés, recopiés, retirés, disques débranchés, fichiers déplacés ou effacés.
//! Quoi qu'il arrive, un morceau aimé qui est encore quelque part reste aimé, et la bibliothèque montre ce qu'il y a sur le disque.
//! GRAINES=1..500 cargo test -p coeur --test hasard : beaucoup plus d'histoires.
use coeur::Core;
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    tag::{Accessor, Tag},
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    fn pick<T: Clone>(&mut self, all: &[T]) -> Option<T> {
        (!all.is_empty()).then(|| all[self.roll(all.len())].clone())
    }
}

/// Huit morceaux différents. Les deux derniers ont la même taille : seul leur titre les distingue.
fn songs(dir: &Path) -> Vec<Vec<u8>> {
    (0..8usize)
        .map(|i| {
            let f = dir.join(format!("{i}.mp3"));
            fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sons/son.mp3"), &f).unwrap();
            let mut t = lofty::read_from_path(&f).unwrap();
            let mut tag = Tag::new(t.primary_tag_type());
            tag.set_title(format!("Titre {i}"));
            tag.set_artist("Nora Velin".into());
            t.clear();
            t.insert_tag(tag);
            t.save_to_path(&f, WriteOptions::default()).unwrap();
            let mut b = fs::read(&f).unwrap();
            b.resize(b.len() + i.min(6) * 16, 0);
            b
        })
        .collect()
}

struct World {
    _tmp: tempfile::TempDir,
    disks: PathBuf,
    /// Là où va ce qu'on débranche.
    drawer: PathBuf,
    core: Arc<Core>,
    songs: Vec<Vec<u8>>,
    dice: Dice,
    names: usize,
    loved: BTreeSet<String>,
    story: Vec<String>,
}

impl World {
    fn new(seed: u64) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let [disks, drawer, models] = ["disques", "tiroir", "modèles"].map(|n| tmp.path().join(n));
        for d in [&disks, &drawer, &models] {
            fs::create_dir(d).unwrap();
        }
        let songs = songs(&models);
        Self { core: Core::open(&tmp.path().join("données")).unwrap(), _tmp: tmp, disks, drawer, songs, dice: Dice(seed * 0x9E37_79B9 + 1), names: 0, loved: Default::default(), story: vec![] }
    }
    fn call(&self, name: &str, args: Value) -> Value {
        self.core.call(name, &args).unwrap_or_else(|e| panic!("{name} : {e}\n{}", self.story.join("\n")))
    }
    fn settle(&self) {
        self.call("rescan", json!({}));
        while self.call("scan_status", json!({}))["running"] == true {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    fn new_name(&mut self) -> String {
        self.names += 1;
        format!("n{}", self.names)
    }
    fn new_disk(&mut self) -> PathBuf {
        let n = self.new_name();
        self.disks.join(n)
    }
    fn dirs(&self, of: &Path) -> Vec<PathBuf> {
        let mut all: Vec<_> = fs::read_dir(of).unwrap().flatten().map(|e| e.path()).collect();
        all.sort();
        all
    }
    fn files(&self) -> Vec<PathBuf> {
        self.dirs(&self.disks).iter().flat_map(|d| self.dirs(d)).collect()
    }
    fn folders(&self) -> Vec<String> {
        self.call("library", json!({}))["folders"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_string()).collect()
    }

    fn step(&mut self) {
        let (disks, files, folders) = (self.dirs(&self.disks), self.files(), self.folders());
        let what = self.dice.roll(12);
        let said = match what {
            0 | 1 => {
                let d = self.new_disk();
                fs::create_dir(&d).unwrap();
                for _ in 0..1 + self.dice.roll(4) {
                    let s = self.dice.roll(self.songs.len());
                    let n = self.new_name();
                    fs::write(d.join(format!("{n}.mp3")), &self.songs[s]).unwrap();
                }
                self.call("add_folder", json!({ "path": d }));
                format!("nouveau dossier {d:?}")
            }
            2 => match self.dice.pick(&disks) {
                // Le dossier change de nom. Parfois la personne ajoute le nouveau, parfois elle retire aussi l'ancien, avant ou après.
                Some(d) => {
                    let to = self.new_disk();
                    fs::rename(&d, &to).unwrap();
                    let how = self.dice.roll(3);
                    if how == 1 {
                        self.call("remove_folder", json!({ "path": d }));
                    }
                    self.call("add_folder", json!({ "path": to }));
                    if how == 2 {
                        self.settle();
                        self.call("remove_folder", json!({ "path": d }));
                    }
                    format!("{d:?} devient {to:?} ({how})")
                }
                None => return,
            },
            3 => match self.dice.pick(&disks) {
                // Recopié ailleurs, avec d'autres dates.
                Some(d) => {
                    let to = self.new_disk();
                    fs::create_dir(&to).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    for f in self.dirs(&d) {
                        fs::write(to.join(f.file_name().unwrap()), fs::read(&f).unwrap()).unwrap();
                    }
                    self.call("add_folder", json!({ "path": to }));
                    format!("{d:?} recopié dans {to:?}")
                }
                None => return,
            },
            4 => match self.dice.pick(&folders) {
                Some(f) => {
                    self.call("remove_folder", json!({ "path": f }));
                    format!("{f} retiré")
                }
                None => return,
            },
            5 => match self.dice.pick(&disks) {
                Some(d) => {
                    fs::rename(&d, self.drawer.join(d.file_name().unwrap())).unwrap();
                    format!("{d:?} débranché")
                }
                None => return,
            },
            6 => match self.dice.pick(&self.dirs(&self.drawer)) {
                Some(d) => {
                    fs::rename(&d, self.disks.join(d.file_name().unwrap())).unwrap();
                    format!("{d:?} rebranché")
                }
                None => return,
            },
            7 => match (self.dice.pick(&files), self.dice.pick(&disks)) {
                (Some(f), Some(d)) => {
                    let to = d.join(format!("{}.mp3", self.new_name()));
                    fs::rename(&f, &to).unwrap();
                    format!("{f:?} déplacé en {to:?}")
                }
                _ => return,
            },
            8 => match self.dice.pick(&files) {
                Some(f) => {
                    fs::remove_file(&f).unwrap();
                    format!("{f:?} effacé")
                }
                None => return,
            },
            9 => match self.dice.pick(&disks) {
                // Retiré autrefois, ou jamais ajouté : elle le remet.
                Some(d) if !folders.iter().any(|f| Path::new(f) == d) => {
                    self.call("add_folder", json!({ "path": d }));
                    format!("{d:?} remis")
                }
                _ => return,
            },
            _ => {
                let l = self.call("library", json!({}));
                let all = l["tracks"].as_array().unwrap().clone();
                match self.dice.pick(&all) {
                    Some(t) => {
                        self.call("set_favorite", json!({ "id": t["id"], "on": true }));
                        self.call("create_playlist", json!({ "name": "p", "tracks": [t["id"]] }));
                        self.loved.insert(t["title"].as_str().unwrap().into());
                        format!("{} aimé", t["title"])
                    }
                    None => return,
                }
            }
        };
        self.story.push(said);
    }

    fn check(&self) {
        let l = self.call("library", json!({}));
        let mut shown: BTreeMap<String, usize> = BTreeMap::new();
        let (mut loved, mut ids) = (BTreeSet::new(), BTreeMap::new());
        for t in l["tracks"].as_array().unwrap() {
            let title = t["title"].as_str().unwrap().to_string();
            *shown.entry(title.clone()).or_default() += 1;
            ids.insert(t["id"].as_i64().unwrap(), title.clone());
            if t["favorite"].is_i64() {
                loved.insert(title);
            }
        }
        // Ce qu'il y a dans les dossiers choisis, pour de vrai.
        let mut there: BTreeMap<String, usize> = BTreeMap::new();
        let mut away = false;
        for f in l["folders"].as_array().unwrap() {
            let dir = Path::new(f["path"].as_str().unwrap());
            if !dir.is_dir() {
                away = true;
                continue;
            }
            for file in self.dirs(dir) {
                let i = self.songs.iter().position(|s| *s == fs::read(&file).unwrap()).unwrap();
                *there.entry(format!("Titre {i}")).or_default() += 1;
            }
        }
        let tell = || self.story.join("\n");
        for (title, n) in &there {
            // Un disque débranché montre encore ses morceaux, en plus.
            let s = shown.get(title).copied().unwrap_or(0);
            assert!(s == *n || (away && s > *n), "« {title} » : {s} à l'écran, {n} sur le disque\n{}", tell());
            assert!(!self.loved.contains(title) || loved.contains(title), "« {title} » n'est plus aimé\n{}", tell());
        }
        if !away {
            assert_eq!(shown, there, "{}", tell());
        }
        // Les playlists ne perdent pas ce qui est encore là.
        let listed: BTreeSet<&String> = l["playlists"].as_array().unwrap().iter().flat_map(|p| p["tracks"].as_array().unwrap()).filter_map(|t| ids.get(&t.as_i64().unwrap())).collect();
        for title in self.loved.iter().filter(|t| there.contains_key(*t)) {
            assert!(listed.contains(title), "« {title} » n'est plus dans sa playlist\n{}", tell());
        }
    }
}

#[test]
fn nothing_loved_is_ever_lost() {
    let seeds = std::env::var("GRAINES").ok().and_then(|g| g.split_once("..").and_then(|(a, b)| Some(a.parse().ok()?..b.parse().ok()?))).unwrap_or(1..13);
    for seed in seeds {
        let mut w = World::new(seed);
        w.story.push(format!("histoire {seed}"));
        for _ in 0..30 {
            w.step();
            w.settle();
            w.check();
        }
    }
}
