//! La bibliothèque sur le disque. Un morceau qui disparaît n'est jamais effacé, seulement caché :
//! un disque débranché ne doit faire perdre ni favoris, ni playlists.
use crate::error::Res;
use rusqlite::{Connection, ErrorCode};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// Les étapes de la base, dans l'ordre. Une étape déjà publiée ne se modifie plus : on en ajoute une.
const STEPS: [&str; 4] = ["
CREATE TABLE folders (path TEXT PRIMARY KEY, added INTEGER NOT NULL);
CREATE TABLE tracks (
  id INTEGER PRIMARY KEY,
  path TEXT NOT NULL UNIQUE,
  folder TEXT NOT NULL,
  size INTEGER NOT NULL,
  modified INTEGER NOT NULL,
  reader INTEGER NOT NULL,             -- version de la lecture : en changer fait tout relire
  refused TEXT,                        -- 'unreadable', 'format', 'noise' : connu, mais pas montré
  absent INTEGER NOT NULL DEFAULT 0,
  title TEXT NOT NULL DEFAULT '',
  artist TEXT NOT NULL DEFAULT '',
  album TEXT,
  album_artist TEXT,
  album_key TEXT NOT NULL DEFAULT '',  -- les morceaux d'un même album ont la même
  track INTEGER,
  disc INTEGER,
  year INTEGER,
  duration REAL NOT NULL DEFAULT 0,
  picture TEXT,
  added INTEGER NOT NULL,
  plays INTEGER NOT NULL DEFAULT 0,
  played INTEGER
);
CREATE TABLE favorites (track INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE, added INTEGER NOT NULL);
CREATE TABLE playlists (id INTEGER PRIMARY KEY, name TEXT NOT NULL, created INTEGER NOT NULL);
CREATE TABLE playlist_tracks (
  playlist INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  track INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
  PRIMARY KEY (playlist, position)
) WITHOUT ROWID;
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
", "
CREATE TABLE devices (id TEXT PRIMARY KEY, name TEXT NOT NULL, key BLOB NOT NULL, added INTEGER NOT NULL, seen INTEGER NOT NULL);
", "
CREATE TABLE web (                     -- ce qui est en ligne
  name TEXT PRIMARY KEY,
  version TEXT NOT NULL,
  size INTEGER NOT NULL,
  track INTEGER UNIQUE REFERENCES tracks(id) ON DELETE SET NULL
);
ALTER TABLE devices ADD COLUMN web BLOB; -- la clé de cet iPhone pour lire la copie en ligne
", "
ALTER TABLE devices ADD COLUMN app TEXT; -- la version de Platine sur cet iPhone ; les premières ne la disaient pas
"];

pub fn open(file: &Path) -> Res<Connection> {
    let damaged = |e: &rusqlite::Error| matches!(e.sqlite_error_code(), Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt));
    let aside = |name: &str| {
        for end in ["", "-wal", "-shm"] {
            let _ = fs::rename(format!("{}{end}", file.display()), format!("{}-{name}{end}", file.display()));
        }
    };
    match connect(file) {
        // Une base abîmée est mise de côté : Platine doit s'ouvrir quand même, avec la copie de la veille si elle est bonne.
        Err(e) if damaged(&e) => {
            aside("abimee");
            if fs::copy(copy_of(file), file).is_ok() {
                match connect(file) {
                    Err(e) if damaged(&e) => aside("copie-abimee"),
                    r => return Ok(r?),
                }
            }
            Ok(connect(file)?)
        }
        r => Ok(r?),
    }
}

fn copy_of(file: &Path) -> PathBuf {
    file.with_extension("copie.db")
}

/// Garde une copie saine de la bibliothèque, refaite une fois par jour : une coupure de courant ou un disque fatigué
/// ne doit pas emporter des années de favoris et de playlists.
pub fn keep_copy(file: &Path) -> Res<()> {
    let copy = copy_of(file);
    let fresh = copy.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(20 * 3600)));
    if fresh {
        return Ok(());
    }
    // Une base abîmée ne se recopie pas : la bonne copie d'avant reste alors en place.
    let part = file.with_extension("copie.part");
    let _ = fs::remove_file(&part);
    Connection::open(file)?.execute("VACUUM INTO ?", [part.to_string_lossy()])?;
    Ok(fs::rename(part, copy)?)
}

fn connect(file: &Path) -> rusqlite::Result<Connection> {
    let mut db = Connection::open(file)?;
    db.busy_timeout(Duration::from_secs(5))?;
    // Un dégât au milieu du fichier ne se verrait sinon que plus tard, et pour toujours.
    let state: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if state != "ok" {
        return Err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT), Some(state)));
    }
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.pragma_update(None, "foreign_keys", true)?;
    let done: usize = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, step) in STEPS.iter().enumerate().skip(done) {
        let tx = db.transaction()?;
        tx.execute_batch(step)?;
        tx.pragma_update(None, "user_version", i + 1)?;
        tx.commit()?;
    }
    Ok(db)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quelqu'un qui avait la première version retrouve tout, et peut relier son iPhone.
    #[test]
    fn grows_from_the_first_version() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("bibliotheque.db");
        {
            let old = Connection::open(&file).unwrap();
            old.execute_batch(STEPS[0]).unwrap();
            old.pragma_update(None, "user_version", 1).unwrap();
            old.execute_batch("INSERT INTO tracks (id, path, folder, size, modified, reader, title, added) VALUES (7, 'a.mp3', 'd', 1, 1, 1, 'Ocre', 5); INSERT INTO favorites VALUES (7, 9); INSERT INTO playlists VALUES (1, 'Du soir', 3); INSERT INTO playlist_tracks VALUES (1, 0, 7);").unwrap();
        }
        let db = open(&file).unwrap();
        let one = |q: &str| db.query_row(q, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(one("SELECT count(*) FROM tracks t JOIN favorites f ON f.track = t.id JOIN playlist_tracks p ON p.track = t.id WHERE title = 'Ocre'"), 1);
        assert_eq!((one("SELECT count(*) FROM devices"), one("PRAGMA user_version")), (0, STEPS.len() as i64));
    }

    /// Une coupure de courant abîme la bibliothèque, au début ou au milieu du fichier : la copie de la veille prend sa place.
    #[test]
    fn a_damaged_library_comes_back() {
        for middle in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let file = tmp.path().join("bibliotheque.db");
            let count = |db: &Connection| db.query_row("SELECT count(*) FROM settings", [], |r| r.get::<_, i64>(0)).unwrap();
            {
                let mut db = open(&file).unwrap();
                let tx = db.transaction().unwrap();
                for i in 0..2000 {
                    tx.execute("INSERT INTO settings VALUES (?, ?)", [i.to_string(), "x".repeat(200)]).unwrap();
                }
                tx.commit().unwrap();
                keep_copy(&file).unwrap();
                assert_eq!(count(&db), 2000);
                // Une fois par jour suffit : celle-ci ne se refait pas.
                db.execute("DELETE FROM settings WHERE key = '5'", []).unwrap();
                keep_copy(&file).unwrap();
            }
            let mut bytes = fs::read(&file).unwrap();
            let from = if middle { bytes.len() / 2 / 4096 * 4096 } else { 0 };
            bytes[from..from + 8192].fill(0xAB);
            fs::write(&file, bytes).unwrap();
            assert_eq!(count(&open(&file).unwrap()), 2000);
            assert_eq!(count(&open(&file).unwrap()), 2000, "et elle le reste");
            assert!(tmp.path().join("bibliotheque.db-abimee").exists());
            // La copie aussi est abîmée : une bibliothèque neuve vaut mieux qu'une appli qui ne s'ouvre pas.
            for f in ["bibliotheque.db", "bibliotheque.copie.db"] {
                fs::write(tmp.path().join(f), vec![b'x'; 9000]).unwrap();
            }
            for end in ["-wal", "-shm"] {
                let _ = fs::remove_file(format!("{}{end}", file.display()));
            }
            assert_eq!(count(&open(&file).unwrap()), 0);
        }
    }

    #[test]
    fn reopens_and_survives_damage() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("bibliotheque.db");
        open(&file).unwrap().execute("INSERT INTO settings VALUES ('a', 'b')", []).unwrap();
        let count = |db: &Connection| db.query_row("SELECT count(*) FROM settings", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(count(&open(&file).unwrap()), 1);
        for end in ["-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{end}", file.display()));
        }
        fs::write(&file, vec![b'x'; 9000]).unwrap();
        assert_eq!(count(&open(&file).unwrap()), 0);
        assert!(tmp.path().join("bibliotheque.db-abimee").exists());
    }
}
