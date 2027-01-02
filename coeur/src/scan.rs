//! Parcourt les dossiers et tient la bibliothèque à jour. Les fichiers de musique sont seulement lus.
use crate::{
    error::Res,
    osu, pictures,
    tags::{self, Refused, Sound, NOT_PLAYED, PLAYED},
    Core,
};
use parking_lot::Mutex;
use rayon::prelude::*;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, Metadata},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        Arc, OnceLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Version de la lecture des morceaux. L'augmenter les fait tous relire au prochain lancement.
const READER: i64 = 1;
/// Morceaux lus avant chaque enregistrement : la bibliothèque se remplit sous les yeux.
const BATCH: usize = 48;

#[derive(Default)]
pub struct Scan {
    state: Mutex<State>,
    listing: AtomicBool,
    done: AtomicUsize,
    total: AtomicUsize,
    /// Augmente à chaque changement de la bibliothèque : l'écran sait quand la redemander.
    changes: AtomicU64,
    /// Morceaux restés dans le cloud (OneDrive) : les lire les téléchargerait.
    pub cloud: AtomicUsize,
    /// Dossiers introuvables : disque débranché, dossier déplacé.
    pub missing: Mutex<HashSet<String>>,
}

#[derive(Default)]
struct State {
    running: bool,
    again: bool,
    error: Option<String>,
    ended: Option<Instant>,
}

#[derive(Serialize)]
pub struct Status {
    running: bool,
    /// Encore en train de chercher les fichiers : le total n'est pas connu.
    listing: bool,
    done: usize,
    total: usize,
    changes: u64,
    error: Option<String>,
}

impl Scan {
    pub fn status(&self) -> Status {
        let s = self.state.lock();
        Status { running: s.running, listing: self.listing.load(Relaxed), done: self.done.load(Relaxed), total: self.total.load(Relaxed), changes: self.changes.load(Relaxed), error: s.error.clone() }
    }
    pub fn changes(&self) -> u64 {
        self.changes.load(Relaxed)
    }
    pub fn changed(&self) {
        self.changes.fetch_add(1, Relaxed);
    }
    pub fn is_old(&self) -> bool {
        let s = self.state.lock();
        !s.running && s.ended.is_none_or(|t| t.elapsed() > Duration::from_secs(10 * 60))
    }
    /// Un parcours en cours ne sait pas ce qui vient de changer : il recommencera.
    pub fn redo(&self) {
        let mut s = self.state.lock();
        s.again = s.running;
    }
}

/// Lance un parcours en tâche de fond. S'il y en a déjà un, il recommencera à la fin.
pub fn start(core: &Arc<Core>) {
    {
        let mut s = core.scan.state.lock();
        if s.running {
            s.again = true;
            return;
        }
        s.running = true;
        s.error = None;
    }
    let worker = core.clone();
    let started = std::thread::Builder::new().name("parcours".into()).spawn(move || loop {
        let error = match catch_unwind(AssertUnwindSafe(|| run(&worker))) {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(e.0),
            Err(_) => Some("La recherche de musique s'est arrêtée toute seule.".into()),
        };
        let mut s = worker.scan.state.lock();
        s.error = error;
        if !std::mem::take(&mut s.again) {
            s.running = false;
            s.ended = Some(Instant::now());
            break;
        }
    });
    if started.is_err() {
        core.scan.state.lock().running = false;
    }
}

struct File {
    path: PathBuf,
    text: String,
    folder: String,
    size: i64,
    modified: i64,
    born: i64,
    cloud: bool,
    song: Option<osu::Song>,
}

struct Known {
    id: i64,
    folder: String,
    size: i64,
    modified: i64,
    reader: i64,
    refused: bool,
    absent: bool,
    picture: Option<String>,
    title: String,
    artist: String,
    duration: f64,
}

/// L'image de chaque dossier qui en a une, et le nom sous lequel elle est rangée une fois réduite.
type Folders = HashMap<PathBuf, (PathBuf, OnceLock<Option<String>>)>;

#[derive(Default)]
struct Found {
    files: Vec<File>,
    images: Folders,
    /// Dossiers impossibles à lire : leurs morceaux ne sont pas perdus pour autant.
    broken: Vec<PathBuf>,
}

fn run(core: &Core) -> Res<()> {
    let scan = &core.scan;
    scan.done.store(0, Relaxed);
    scan.total.store(0, Relaxed);
    scan.listing.store(true, Relaxed);

    let folders: Vec<String> = core.db.lock().prepare("SELECT path FROM folders")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut found = Found::default();
    let mut missing = HashSet::new();
    for f in &folders {
        if !list(f, &mut found, &scan.done) {
            missing.insert(f.clone());
        }
    }
    if std::mem::replace(&mut *scan.missing.lock(), missing.clone()) != missing {
        scan.changed();
    }

    let known = known(core)?;
    let here: HashSet<&str> = found.files.iter().map(|f| f.text.as_str()).collect();
    let gone = |path: &str, k: &Known| !k.absent && folders.contains(&k.folder) && !missing.contains(&k.folder) && !here.contains(path) && !found.broken.iter().any(|b| Path::new(path).starts_with(b));

    // Un fichier déplacé ou renommé garde ses favoris et ses playlists : on le reconnaît parmi les disparus,
    // ou parmi ceux d'un dossier introuvable. Un disque change de lettre, un dossier change de nom : c'est souvent le nouveau qu'on ajoute d'abord.
    let mut lost: Lost = HashMap::new();
    let pictures = core.pictures.names();
    let (mut leaving, mut back, mut bare, mut to_read, mut cloud) = (vec![], vec![], vec![], vec![], 0);
    for (path, k) in &known {
        let leaves = gone(path, k);
        if leaves {
            leaving.push(k.id);
        }
        if (leaves || ((k.absent || missing.contains(&k.folder)) && !here.contains(path.as_str()))) && !k.refused {
            lost.entry(k.size).or_default().push(k);
        }
    }
    for f in &found.files {
        // Une pochette effacée par un nettoyage du disque : relire le morceau la refait.
        let whole = |k: &Known| k.picture.as_ref().is_none_or(|p| pictures.contains(p));
        match known.get(&f.text) {
            Some(k) if k.size == f.size && k.modified == f.modified && ((k.reader == READER && whole(k)) || f.cloud) => {
                if k.absent || k.folder != f.folder {
                    back.push((k.id, &f.folder));
                }
                if k.picture.is_none() && !k.refused && f.path.parent().is_some_and(|d| found.images.contains_key(d)) {
                    bare.push((k.id, f));
                }
            }
            _ if f.cloud => cloud += 1,
            _ => to_read.push(f),
        }
    }
    scan.cloud.store(cloud, Relaxed);
    scan.done.store(0, Relaxed);
    scan.total.store(to_read.len(), Relaxed);
    scan.listing.store(false, Relaxed);

    if !leaving.is_empty() || !back.is_empty() || !bare.is_empty() {
        let pictures: Vec<_> = bare.iter().filter_map(|(id, f)| Some((id, of_folder(core, f, &found.images)?))).collect();
        let mut db = core.db.lock();
        let tx = db.transaction()?;
        for id in &leaving {
            tx.execute("UPDATE tracks SET absent = 1 WHERE id = ?", [id])?;
        }
        for (id, folder) in &back {
            // Le dossier a pu être retiré pendant le parcours.
            tx.execute("UPDATE tracks SET absent = 0, folder = ?2 WHERE id = ?1 AND EXISTS (SELECT 1 FROM folders WHERE path = ?2)", params![id, folder])?;
        }
        for (id, picture) in &pictures {
            tx.execute("UPDATE tracks SET picture = ?2 WHERE id = ?1", params![id, picture])?;
        }
        inherit(&tx)?;
        tx.commit()?;
        scan.changed();
    }

    // Quatre lectures à la fois : assez pour un SSD, sans affoler un disque dur ni le reste du PC.
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(4);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|e| crate::Error(e.to_string()))?;
    for batch in to_read.chunks(BATCH) {
        let read: Vec<_> = pool.install(|| {
            batch
                .par_iter()
                .map(|f| {
                    let r = examine(core, f, &found.images);
                    scan.done.fetch_add(1, Relaxed);
                    (*f, r)
                })
                .collect()
        });
        save(core, &read, &known, &mut lost)?;
        scan.changed();
    }
    if !to_read.is_empty() {
        let mut db = core.db.lock();
        let tx = db.transaction()?;
        inherit(&tx)?;
        tx.commit()?;
    }

    let used: HashSet<String> = core.db.lock().prepare("SELECT DISTINCT picture FROM tracks WHERE picture IS NOT NULL")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    core.pictures.sweep(&used);
    Ok(())
}

fn known(core: &Core) -> Res<HashMap<String, Known>> {
    let db = core.db.lock();
    let mut q = db.prepare("SELECT path, id, folder, size, modified, reader, refused IS NOT NULL, absent, picture, title, artist, duration FROM tracks")?;
    let all = q.query_map([], |r| {
        Ok((
            r.get(0)?,
            Known { id: r.get(1)?, folder: r.get(2)?, size: r.get(3)?, modified: r.get(4)?, reader: r.get(5)?, refused: r.get(6)?, absent: r.get(7)?, picture: r.get(8)?, title: r.get(9)?, artist: r.get(10)?, duration: r.get(11)? },
        ))
    })?;
    Ok(all.collect::<Result<_, _>>()?)
}

/// Ce que contient un dossier et tous ceux qu'il renferme. Faux s'il est introuvable.
fn list(root: &str, found: &mut Found, count: &AtomicUsize) -> bool {
    let mut stack = vec![(PathBuf::from(root), 0)];
    let mut first = true;
    while let Some((dir, depth)) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) if first => return false,
            Err(_) => {
                found.broken.push(dir);
                continue;
            }
        };
        first = false;
        let (mut files, mut images, mut maps) = (vec![], vec![], vec![]);
        for entry in entries {
            let Ok(entry) = entry else {
                found.broken.push(dir.clone());
                continue;
            };
            let (path, name) = (entry.path(), entry.file_name());
            let (Some(text), Some(name), Ok(kind)) = (path.to_str(), name.to_str(), entry.file_type()) else { continue };
            if name.starts_with("._") || ["$recycle.bin", "system volume information", ".git"].contains(&name.to_lowercase().as_str()) || name.starts_with(".Trash") {
                continue;
            }
            if kind.is_dir() {
                // Les raccourcis vers d'autres dossiers ne comptent pas comme des dossiers : pas de boucle sans fin.
                if depth < 40 {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let ext = tags::extension(&path);
            match ext.as_str() {
                "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" => images.push(path),
                "osu" => maps.push(path),
                e if PLAYED.iter().any(|(p, _)| *p == e) || NOT_PLAYED.contains(&e) => {
                    let meta = if kind.is_symlink() { fs::metadata(&path) } else { entry.metadata() };
                    let Some(meta) = meta.ok().filter(Metadata::is_file) else { continue };
                    let modified = millis(meta.modified());
                    let born = Some(millis(meta.created())).filter(|&b| b > 0).unwrap_or(modified);
                    files.push(File { text: text.into(), folder: root.into(), size: meta.len() as i64, modified, born, cloud: in_cloud(&meta), song: None, path });
                }
                _ => {}
            }
        }
        if !maps.is_empty() {
            let songs = osu::songs(maps.iter().map(PathBuf::as_path));
            files.retain_mut(|f| {
                let name = f.path.file_name().unwrap_or_default().to_string_lossy();
                f.song = songs.iter().find(|s| s.audio.eq_ignore_ascii_case(&name)).cloned();
                f.song.is_some()
            });
        } else if let Some(image) = pictures::of_folder(&images, files.len() <= 30).filter(|_| !files.is_empty()) {
            found.images.insert(dir, (image.clone(), OnceLock::new()));
        }
        count.fetch_add(files.len(), Relaxed);
        found.files.append(&mut files);
    }
    true
}

fn millis(t: std::io::Result<SystemTime>) -> i64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64)
}

/// Un fichier que OneDrive n'a pas gardé sur ce PC : le lire le téléchargerait.
#[cfg(windows)]
fn in_cloud(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}
#[cfg(not(windows))]
fn in_cloud(_: &Metadata) -> bool {
    false
}

fn of_folder(core: &Core, f: &File, images: &Folders) -> Option<String> {
    let (image, kept) = images.get(f.path.parent()?)?;
    kept.get_or_init(|| core.pictures.keep_file(image)).clone()
}

/// Lit un morceau, et range sa pochette.
fn examine(core: &Core, f: &File, images: &Folders) -> Result<(Sound, Option<String>), Refused> {
    if NOT_PLAYED.contains(&tags::extension(&f.path).as_str()) {
        return Err(Refused::Format);
    }
    let mut sound = tags::read(&f.path)?;
    let mut picture = None;
    if let Some(song) = &f.song {
        // Dans osu!, les étiquettes du fichier sont souvent vides ou fausses : le jeu sait mieux.
        for (to, from) in [(&mut sound.title, &song.title), (&mut sound.artist, &song.artist)] {
            if !from.is_empty() {
                to.clone_from(from);
            }
        }
        sound.named = true;
        sound.album = None;
        picture = song.background.as_ref().and_then(|b| core.pictures.keep_file(&f.path.with_file_name(b)));
    }
    let picture = picture.or_else(|| core.pictures.keep(&sound.picture.take()?)).or_else(|| of_folder(core, f, images));
    sound.picture = None;
    Ok((sound, picture))
}

/// Un morceau caché dont le même fichier est visible ailleurs lui laisse ses favoris, ses playlists et ses écoutes :
/// on recopie sa musique sur un nouveau disque, on ajoute le nouveau dossier, puis on retire l'ancien.
pub fn inherit(tx: &rusqlite::Transaction) -> Res<()> {
    let pairs: Vec<(i64, i64)> = tx
        .prepare(
            "SELECT o.id, min(n.id) FROM tracks o JOIN tracks n ON n.size = o.size AND n.title = o.title AND n.artist = o.artist AND abs(n.duration - o.duration) < 1 AND n.absent = 0 AND n.refused IS NULL
             WHERE o.absent = 1 AND o.refused IS NULL AND (o.plays > 0 OR o.id IN (SELECT track FROM favorites) OR o.id IN (SELECT track FROM playlist_tracks)) GROUP BY o.id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (old, new) in pairs {
        tx.execute("INSERT INTO favorites (track, added) SELECT ?2, added FROM favorites WHERE track = ?1 ON CONFLICT DO NOTHING", [old, new])?;
        tx.execute("DELETE FROM favorites WHERE track = ?", [old])?;
        tx.execute("UPDATE playlist_tracks SET track = ?2 WHERE track = ?1", [old, new])?;
        tx.execute(
            "UPDATE tracks SET plays = tracks.plays + o.plays, played = max(coalesce(tracks.played, o.played), coalesce(o.played, tracks.played)), added = min(tracks.added, o.added)
             FROM (SELECT plays, played, added FROM tracks WHERE id = ?1) o WHERE id = ?2",
            [old, new],
        )?;
        tx.execute("UPDATE tracks SET plays = 0, played = NULL WHERE id = ?", [old])?;
    }
    Ok(())
}

type Read<'a> = (&'a File, Result<(Sound, Option<String>), Refused>);
/// Les morceaux introuvables, par taille de fichier.
type Lost<'a> = HashMap<i64, Vec<&'a Known>>;

/// Ce nouveau fichier est-il un disparu qui a changé de place ou de nom ? La date du fichier ne bouge pas dans ce cas ;
/// si elle a bougé (fichier copié à nouveau), il faut que le morceau dise la même chose de lui-même.
/// La date et la taille seules ne suffisent que pour un fichier sans titre, qui portait celui de son ancien nom :
/// deux morceaux différents peuvent avoir les mêmes, et l'un prendrait les favoris de l'autre.
fn same_as(f: &File, s: &Sound, lost: &mut Lost) -> Option<i64> {
    let list = lost.get_mut(&f.size)?;
    let says = |k: &&Known| k.title == s.title && k.artist == s.artist && (k.duration - s.duration).abs() < 1.0;
    let dated = |k: &&Known| k.modified == f.modified;
    let i = list
        .iter()
        .position(|k| dated(k) && says(k))
        .or_else(|| if !s.named && list.iter().filter(|k| dated(k)).count() == 1 { list.iter().position(dated) } else { None })
        .or_else(|| list.iter().position(says))?;
    Some(list.swap_remove(i).id)
}

fn save(core: &Core, batch: &[Read], known: &HashMap<String, Known>, lost: &mut Lost) -> Res<()> {
    let now = crate::now();
    let mut db = core.db.lock();
    let tx = db.transaction()?;
    for (f, read) in batch {
        // Le dossier a pu être retiré pendant la lecture.
        if tx.query_row("SELECT 1 FROM folders WHERE path = ?", [&f.folder], |_| Ok(())).optional()?.is_none() {
            continue;
        }
        let mut id = known.get(&f.text).map(|k| k.id);
        let nothing = Sound::default();
        let (sound, picture, refused) = match read {
            Ok((s, p)) => (s, p.as_deref(), None),
            Err(Refused::Unreadable) => (&nothing, None, Some("unreadable")),
            Err(Refused::Format) => (&nothing, None, Some("format")),
            Err(Refused::Noise) => (&nothing, None, Some("noise")),
        };
        if id.is_none() && refused.is_none() {
            id = same_as(f, sound, lost);
        }
        if id.is_none() {
            tx.execute("INSERT INTO tracks (path, folder, size, modified, reader, added) VALUES (?, ?, ?, ?, ?, ?)", params![f.text, f.folder, f.size, f.modified, READER, f.born.min(now)])?;
            id = Some(tx.last_insert_rowid());
        }
        tx.execute(
            "UPDATE tracks SET path = ?, folder = ?, size = ?, modified = ?, reader = ?, refused = ?, absent = 0, title = ?, artist = ?, album = ?, album_artist = ?, album_key = ?,
             track = ?, disc = ?, year = ?, duration = ?, picture = ? WHERE id = ?",
            params![
                f.text, f.folder, f.size, f.modified, READER, refused, sound.title, sound.artist, sound.album, sound.album_artist, album_key(sound, &f.path),
                sound.track, sound.disc, sound.year, sound.duration, picture, id
            ],
        )?;
    }
    Ok(tx.commit()?)
}

/// Les morceaux d'un même album ont la même clé : son nom, avec l'artiste de l'album ou, à défaut, le dossier où il est rangé.
fn album_key(s: &Sound, file: &Path) -> String {
    let Some(album) = &s.album else { return String::new() };
    let owner = match &s.album_artist {
        Some(a) => a.to_lowercase(),
        None => {
            let dir = file.parent().unwrap_or(file);
            let disc = dir.file_name().is_some_and(|n| is_disc(&n.to_string_lossy()));
            (if disc { dir.parent().unwrap_or(dir) } else { dir }).to_string_lossy().to_lowercase()
        }
    };
    format!("{}\u{1f}{owner}", album.to_lowercase())
}

/// « CD1 », « Disc 2 », « Disque 3 » : le même album, rangé en plusieurs dossiers.
fn is_disc(name: &str) -> bool {
    let n = name.to_lowercase();
    ["cd", "disc", "disk", "disque"].iter().any(|p| n.strip_prefix(p).is_some_and(|r| !r.is_empty() && r.trim_matches([' ', '-', '_', '.']).chars().all(|c| c.is_ascii_digit())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_album() {
        let s = |album: &str, by: Option<&str>| Sound { album: Some(album.into()), album_artist: by.map(Into::into), ..Default::default() };
        let key = |s: &Sound, p: &str| album_key(s, Path::new(p));
        assert_eq!(key(&s("Mur", None), "m/Mur/CD1/a.mp3"), key(&s("mur", None), "m/Mur/Disc 2/b.mp3"));
        assert_ne!(key(&s("Best of", None), "m/Un/a.mp3"), key(&s("Best of", None), "m/Deux/a.mp3"));
        assert_eq!(key(&s("Best of", Some("Un")), "m/Un/a.mp3"), key(&s("Best Of", Some("un")), "ailleurs/a.mp3"));
        assert_eq!(key(&Sound::default(), "m/a.mp3"), "");
        assert!(is_disc("CD 1") && is_disc("disque-2") && !is_disc("Disco") && !is_disc("CD") && !is_disc("Discovery"));
    }
}
