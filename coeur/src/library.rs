//! Ce que l'on fait de la bibliothèque : la montrer, choisir les dossiers, les favoris et les playlists.
use crate::{error::Res, now, scan, Core, Error};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{atomic::Ordering::Relaxed, Arc},
};

/// Ce que l'écran voit d'un morceau.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    id: i64,
    title: String,
    artist: String,
    album: Option<String>,
    album_artist: Option<String>,
    album_key: String,
    track: Option<u32>,
    disc: Option<u32>,
    year: Option<u32>,
    duration: f64,
    picture: Option<String>,
    added: i64,
    favorite: Option<i64>,
    plays: u32,
    played: Option<i64>,
    /// « mp3 », « flac »…
    kind: String,
    /// En octets.
    size: i64,
    /// Son nom dans la copie en ligne, s'il y est.
    #[serde(skip_serializing_if = "Option::is_none")]
    web: Option<String>,
}

#[derive(Serialize)]
pub struct Folder {
    path: String,
    present: bool,
    tracks: u32,
}

#[derive(Serialize)]
pub struct Playlist {
    id: i64,
    name: String,
    created: i64,
    tracks: Vec<i64>,
}

/// Les fichiers trouvés mais pas montrés, et pourquoi.
#[derive(Serialize, Default)]
pub struct Aside {
    unreadable: u32,
    format: u32,
    noise: u32,
    cloud: usize,
}

#[derive(Serialize)]
pub struct Library {
    tracks: Vec<Track>,
    folders: Vec<Folder>,
    playlists: Vec<Playlist>,
    aside: Aside,
}

const SEEN: &str = "absent = 0 AND refused IS NULL";

pub fn read(core: &Core) -> Res<Library> {
    let missing = core.scan.missing.lock().clone();
    let db = core.db.lock();
    let tracks = db
        .prepare(&format!(
            "SELECT t.id, title, artist, album, album_artist, album_key, t.track, disc, year, duration, picture, t.added, f.added, plays, played
             , path, t.size, w.name FROM tracks t LEFT JOIN favorites f ON f.track = t.id LEFT JOIN web w ON w.track = t.id WHERE {SEEN} ORDER BY t.id"
        ))?
        .query_map([], |r| {
            Ok(Track {
                id: r.get(0)?, title: r.get(1)?, artist: r.get(2)?, album: r.get(3)?, album_artist: r.get(4)?, album_key: r.get(5)?, track: r.get(6)?, disc: r.get(7)?,
                year: r.get(8)?, duration: r.get(9)?, picture: r.get(10)?, added: r.get(11)?, favorite: r.get(12)?, plays: r.get(13)?, played: r.get(14)?,
                kind: crate::tags::extension(Path::new(&r.get::<_, String>(15)?)), size: r.get(16)?, web: r.get(17)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let folders = db
        .prepare(&format!("SELECT f.path, (SELECT count(*) FROM tracks WHERE folder = f.path AND {SEEN}) FROM folders f ORDER BY added"))?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?
        .map(|r| r.map(|(path, tracks)| Folder { present: !missing.contains(&path), path, tracks }))
        .collect::<Result<_, _>>()?;
    let mut playlists: Vec<Playlist> = db
        .prepare("SELECT id, name, created FROM playlists ORDER BY created, id")?
        .query_map([], |r| Ok(Playlist { id: r.get(0)?, name: r.get(1)?, created: r.get(2)?, tracks: vec![] }))?
        .collect::<Result<_, _>>()?;
    let mut inside = db.prepare(&format!("SELECT p.track FROM playlist_tracks p JOIN tracks t ON t.id = p.track WHERE playlist = ? AND {SEEN} ORDER BY position"))?;
    for p in &mut playlists {
        p.tracks = inside.query_map([p.id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    }
    let mut aside = Aside { cloud: core.scan.cloud.load(Relaxed), ..Default::default() };
    let mut why = db.prepare("SELECT refused, count(*) FROM tracks WHERE absent = 0 AND refused IS NOT NULL GROUP BY refused")?;
    for row in why.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))? {
        match row? {
            (w, n) if w == "unreadable" => aside.unreadable = n,
            (w, n) if w == "format" => aside.format = n,
            (_, n) => aside.noise = n,
        }
    }
    Ok(Library { tracks, folders, playlists, aside })
}

/// Ce que voit un iPhone : la musique et les playlists, sans rien dire des dossiers du PC.
/// `at` : pour la copie en ligne, le moment où elle a été faite. L'iPhone sait peut-être déjà plus récent.
pub fn for_phone(core: &Core, at: Option<i64>) -> Res<String> {
    let l = read(core)?;
    Ok(serde_json::to_string(&serde_json::json!({ "tracks": l.tracks, "playlists": l.playlists, "web": crate::web::tag(core), "at": at, "app": core.news.phone() }))?)
}

/// L'endroit que désigne un chemin, quelle que soit la façon de l'écrire : un nom court (« RUNNER~1 »), un lien
/// vers un autre dossier, ou des majuscules, que Windows ne distingue pas.
fn place(p: &Path) -> PathBuf {
    let real = std::fs::canonicalize(p).unwrap_or_else(|_| p.into());
    if cfg!(windows) {
        real.to_string_lossy().to_lowercase().into()
    } else {
        real
    }
}

pub fn add_folder(core: &Arc<Core>, path: &str) -> Res<()> {
    // « D:\Musique\ » et « D:\Musique » sont le même dossier.
    let dir: PathBuf = Path::new(path.trim()).components().collect();
    if dir.is_file() {
        return Err("C'est un fichier. Choisis plutôt le dossier où il se trouve.".into());
    }
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("Ce dossier est introuvable.".into());
    }
    let text = dir.to_str().ok_or("Le nom de ce dossier contient des caractères que Platine ne sait pas lire.")?;
    let known: Vec<String> = core.db.lock().prepare("SELECT path FROM folders")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    // Sans tenir la base : un disque réseau endormi met parfois longtemps à répondre.
    let new = place(&dir);
    let mut inside = vec![];
    for k in known {
        let old = place(Path::new(&k));
        if new.starts_with(&old) {
            return Err(if new == old { "Ce dossier est déjà dans ta bibliothèque.".into() } else { Error(format!("Ce dossier est déjà compris dans « {k} ».")) });
        }
        if old.starts_with(&new) {
            inside.push(k);
        }
    }
    {
        let mut db = core.db.lock();
        let tx = db.transaction()?;
        // Le nouveau dossier contient ceux-là : il les remplace, leurs morceaux restent.
        for k in &inside {
            tx.execute("DELETE FROM folders WHERE path = ?", [k])?;
        }
        tx.execute("INSERT INTO folders (path, added) VALUES (?, ?)", params![text, now()])?;
        tx.commit()?;
    }
    core.scan.changed();
    scan::start(core);
    Ok(())
}

/// Les morceaux sont cachés, pas oubliés : remettre le dossier rend aussi les favoris et les playlists.
pub fn remove_folder(core: &Core, path: &str) -> Res<()> {
    let mut db = core.db.lock();
    let tx = db.transaction()?;
    tx.execute("DELETE FROM folders WHERE path = ?", [path])?;
    tx.execute("UPDATE tracks SET absent = 1 WHERE folder = ?", [path])?;
    scan::inherit(&tx)?;
    tx.commit()?;
    drop(db);
    core.scan.missing.lock().remove(path);
    core.scan.changed();
    core.scan.redo();
    Ok(())
}

pub fn set_favorite(core: &Core, id: i64, on: bool) -> Res<()> {
    let db = core.db.lock();
    if on {
        db.execute("INSERT INTO favorites (track, added) SELECT id, ?2 FROM tracks WHERE id = ?1 ON CONFLICT DO NOTHING", params![id, now()])?;
    } else {
        db.execute("DELETE FROM favorites WHERE track = ?", [id])?;
    }
    Ok(())
}

fn name(raw: &str) -> Res<String> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    match name.chars().count() {
        0 => Err("Donne un nom à ta playlist.".into()),
        1..=100 => Ok(name),
        _ => Err("Ce nom est trop long.".into()),
    }
}

pub fn create_playlist(core: &Core, raw: &str, tracks: &[i64]) -> Res<i64> {
    let name = name(raw)?;
    let mut db = core.db.lock();
    let tx = db.transaction()?;
    tx.execute("INSERT INTO playlists (name, created) VALUES (?, ?)", params![name, now()])?;
    let id = tx.last_insert_rowid();
    fill(&tx, id, tracks)?;
    tx.commit()?;
    Ok(id)
}

pub fn rename_playlist(core: &Core, id: i64, raw: &str) -> Res<()> {
    let name = name(raw)?;
    match core.db.lock().execute("UPDATE playlists SET name = ? WHERE id = ?", params![name, id])? {
        0 => Err("Cette playlist n'existe plus.".into()),
        _ => Ok(()),
    }
}

pub fn delete_playlist(core: &Core, id: i64) -> Res<()> {
    core.db.lock().execute("DELETE FROM playlists WHERE id = ?", [id])?;
    Ok(())
}

/// Remplace le contenu d'une playlist.
pub fn set_playlist(core: &Core, id: i64, tracks: &[i64]) -> Res<()> {
    change(core, id, |_| tracks.to_vec())
}

/// Ajoute à la fin, sans que l'écran ait besoin de connaître le reste.
pub fn add_to_playlist(core: &Core, id: i64, tracks: &[i64]) -> Res<()> {
    change(core, id, |now| [&now, tracks].concat())
}

/// `new` : ce qu'une playlist devient, d'après ce que l'écran en voit. Ses morceaux absents du moment (disque débranché)
/// restent, à la fin : l'écran ne les voit pas, il ne peut donc pas avoir voulu les retirer.
fn change(core: &Core, id: i64, new: impl FnOnce(Vec<i64>) -> Vec<i64>) -> Res<()> {
    let mut db = core.db.lock();
    let tx = db.transaction()?;
    if tx.query_row("SELECT 1 FROM playlists WHERE id = ?", [id], |_| Ok(())).optional()?.is_none() {
        return Err("Cette playlist n'existe plus.".into());
    }
    let all: Vec<(i64, bool)> = tx
        .prepare(&format!("SELECT p.track, {SEEN} FROM playlist_tracks p JOIN tracks t ON t.id = p.track WHERE playlist = ? ORDER BY position"))?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let those = |seen: bool| all.iter().filter(|(_, s)| *s == seen).map(|(t, _)| *t).collect::<Vec<_>>();
    tx.execute("DELETE FROM playlist_tracks WHERE playlist = ?", [id])?;
    fill(&tx, id, &[new(those(true)), those(false)].concat())?;
    Ok(tx.commit()?)
}

fn fill(tx: &rusqlite::Transaction, id: i64, tracks: &[i64]) -> Res<()> {
    let mut add = tx.prepare("INSERT INTO playlist_tracks (playlist, position, track) SELECT ?1, ?2, id FROM tracks WHERE id = ?3")?;
    for (i, t) in tracks.iter().enumerate() {
        add.execute(params![id, i as i64, t])?;
    }
    Ok(())
}

pub fn count_play(core: &Core, id: i64) -> Res<()> {
    core.db.lock().execute("UPDATE tracks SET plays = plays + 1, played = ? WHERE id = ?", params![now(), id])?;
    Ok(())
}

/// Une note que l'écran se laisse à lui-même : la file d'attente, le volume…
#[derive(Deserialize, Serialize)]
pub struct Note(pub serde_json::Value);

pub fn get_note(core: &Core, key: &str) -> Res<Option<Note>> {
    let text: Option<String> = core.db.lock().query_row("SELECT value FROM settings WHERE key = ?", [key], |r| r.get(0)).optional()?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
}

pub fn set_note(core: &Core, key: &str, note: &Note) -> Res<()> {
    core.db.lock().execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2", params![key, serde_json::to_string(note)?])?;
    Ok(())
}
