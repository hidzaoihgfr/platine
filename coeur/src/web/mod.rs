//! La copie en ligne : la musique rangée dans un espace privé, pour l'écouter loin du PC, même éteint.
//! Platine y envoie les morceaux, les pochettes et la bibliothèque. L'iPhone les lit avec une clé à lui, qui ne sait que lire.
//! Les fichiers de musique sont seulement lus, ici comme ailleurs.
mod b2;
mod s3;

pub use s3::agent;

use crate::{error::Res, library, now, phone, proof, tags, Core, Error};
use parking_lot::Mutex;
use rusqlite::{params, OptionalExtension};
use s3::{Key, Place, Space, Trouble};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fs::File,
    io::{self, Read, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        Arc, OnceLock,
    },
    time::{Duration, Instant},
};

/// Backblaze offre dix milliards d'octets. On s'arrête un peu avant : rien ne doit jamais coûter un centime.
const OFFERED: u64 = 10_000_000_000;
const LIMIT: u64 = OFFERED / 100 * 98;
/// Trois fichiers à la fois : assez pour ne pas attendre, trop peu pour étouffer la connexion de la maison.
const HANDS: usize = 3;
/// La bibliothèque en ligne suit celle du PC, sans être renvoyée à chaque geste.
const CALM: Duration = Duration::from_secs(30);
/// Un fichier illisible ne bloque pas les autres : on le retente plus tard.
const SKIPPED: Duration = Duration::from_secs(30 * 60);
const LIBRARY: &str = "bibliotheque";
/// Tout ce que Platine met en ligne commence ainsi. Le reste n'est pas à lui : il n'y touche jamais.
const OURS: [&str; 3] = ["morceaux/", "pochettes/", LIBRARY];

/// Une raison d'attendre que seul Windows connaît : un jeu en plein écran, un partage de connexion.
pub type Brake = Box<dyn Fn() -> Option<&'static str> + Send + Sync>;

#[derive(Serialize, Deserialize, Clone)]
struct Account {
    /// Change chaque fois que l'on se relie : les iPhone savent alors qu'il leur faut une autre clé.
    tag: String,
    /// La clé donnée par la personne. Elle sert à en créer de plus limitées, et à les retirer.
    owner: Key,
    place: Place,
    bucket: String,
    /// La clé de ce PC, pour cet espace seulement.
    key: Key,
    /// Vrai si la clé donnée ne peut pas en créer d'autres : elle sert alors à tout, et aux iPhone aussi.
    #[serde(default)]
    shared: bool,
    #[serde(default)]
    paused: bool,
    /// Les clés d'iPhone retirés, que Backblaze n'a pas encore supprimées.
    #[serde(default)]
    revoked: Vec<String>,
    /// Ce qu'un autre Platine garde sur le même compte : autant de place en moins.
    #[serde(default)]
    others: Vec<Other>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Other {
    id: String,
    name: String,
    bytes: u64,
}

#[derive(Default)]
struct Progress {
    sending: bool,
    /// Morceaux en ligne, sur ceux qui doivent l'être.
    done: usize,
    total: usize,
    /// Ceux pour lesquels il n'y a plus de place.
    left: usize,
    /// Octets qui restent à envoyer.
    ahead: u64,
    sent: u64,
    since: Option<Instant>,
    error: Option<Trouble>,
    wait: Option<&'static str>,
}

#[derive(Default)]
pub struct Web {
    account: Mutex<Option<Account>>,
    progress: Mutex<Progress>,
    /// Change quand on relie, met en pause ou arrête : un envoi en cours sait qu'il ne sert plus.
    turn: AtomicU64,
    /// Augmente à chaque favori, playlist ou écoute.
    touched: AtomicU64,
    skipped: Mutex<HashMap<String, Instant>>,
    published: Mutex<Option<(String, Instant)>>,
    /// Une clé d'iPhone à la fois : deux demandes ensemble n'en créent pas deux.
    making: Mutex<()>,
    /// Pour les essais : un autre hébergeur, et la place qu'il offre.
    host: OnceLock<(String, u64)>,
    brake: OnceLock<Brake>,
    /// Vrai pendant que la copie d'un ancien PC s'efface.
    cleaning: AtomicBool,
}

impl Web {
    pub fn touch(&self) {
        self.touched.fetch_add(1, Relaxed);
    }
    pub fn use_host(&self, url: &str, room: u64) {
        let _ = self.host.set((url.into(), room));
    }
    pub fn set_brake(&self, b: Brake) {
        let _ = self.brake.set(b);
    }
    fn host(&self) -> &str {
        self.host.get().map_or(b2::HOST, |h| &h.0)
    }
    fn room(&self) -> u64 {
        self.host.get().map_or(LIMIT, |h| h.1)
    }
    fn wait(&self) -> Option<&'static str> {
        self.brake.get().and_then(|b| b())
    }
    fn is(&self, turn: u64) -> bool {
        self.turn.load(Relaxed) == turn
    }
}

// --- Relier, mettre en pause, arrêter

/// Retrouve la clé au lancement. Illisible (bibliothèque copiée d'un autre PC) : il faudra se relier.
pub fn load(core: &Core) -> Res<()> {
    let Some(library::Note(Value::String(sealed))) = library::get_note(core, "web")? else { return Ok(()) };
    *core.web.account.lock() = proof::unhex(&sealed).and_then(|s| core.vault.unseal(&s)).and_then(|t| serde_json::from_slice(&t).ok());
    Ok(())
}

fn save(core: &Core, a: Option<Account>) -> Res<()> {
    match &a {
        Some(a) => {
            let sealed = core.vault.seal(&serde_json::to_vec(a)?).ok_or("Windows n'a pas pu protéger la clé.")?;
            library::set_note(core, "web", &library::Note(json!(proof::hex(&sealed))))?;
        }
        None => drop(core.db.lock().execute("DELETE FROM settings WHERE key = 'web'", [])?),
    }
    *core.web.account.lock() = a;
    Ok(())
}

pub fn status(core: &Core) -> Res<Value> {
    let bytes: i64 = core.db.lock().query_row("SELECT coalesce(sum(size), 0) FROM web", [], |r| r.get(0))?;
    let (on, paused) = core.web.account.lock().as_ref().map_or((false, false), |a| (true, a.paused));
    let (others, cleaning) = (others(core), core.web.cleaning.load(Relaxed));
    let p = core.web.progress.lock();
    // Le temps restant n'a de sens qu'après quelques secondes d'envoi.
    let seconds = p.since.filter(|t| p.sending && p.sent > 0 && t.elapsed() > Duration::from_secs(4)).map(|t| (p.ahead as f64 * t.elapsed().as_secs_f64() / p.sent as f64) as u64);
    Ok(json!({ "on": on, "paused": paused, "sending": p.sending, "done": p.done, "total": p.total, "left": p.left, "bytes": bytes, "limit": OFFERED, "seconds": seconds, "error": p.error.as_ref().map(Trouble::phrase), "refused": p.error == Some(Trouble::Refused), "wait": p.wait, "others": others, "cleaning": cleaning }))
}

/// La place prise sur ce compte par un autre Platine, en octets.
fn others(core: &Core) -> u64 {
    core.web.account.lock().as_ref().map_or(0, |a| a.others.iter().map(|o| o.bytes).sum())
}

/// Vrai tant qu'il y a une copie à tenir à jour : Platine reste alors là, même sans fenêtre.
pub fn is_on(core: &Core) -> bool {
    core.web.account.lock().as_ref().is_some_and(|a| !a.paused)
}
pub fn is_sending(core: &Core) -> bool {
    let p = core.web.progress.lock();
    p.sending && p.wait.is_none() && p.error.is_none()
}
/// Ce qui dit aux iPhone qu'une copie existe, et si leur clé est encore la bonne.
pub fn tag(core: &Core) -> Option<String> {
    core.web.account.lock().as_ref().map(|a| a.tag.clone())
}

/// Une clé toute neuve met parfois quelques secondes à ouvrir la porte.
fn patient<T>(job: impl Fn() -> Result<T, Trouble>) -> Result<T, Trouble> {
    for _ in 0..6 {
        match job() {
            Err(Trouble::Refused | Trouble::Away) => std::thread::sleep(Duration::from_millis(1500)),
            r => return r,
        }
    }
    job()
}

/// Se relie à Backblaze avec la clé que la personne vient d'y créer.
pub fn link(core: &Arc<Core>, id: &str, secret: &str) -> Res<()> {
    let clean = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let owner = Key { id: clean(id), secret: clean(secret) };
    if owner.id.is_empty() || owner.secret.is_empty() {
        return Err("Recopie les deux lignes : « keyID » et « applicationKey ».".into());
    }
    let s = b2::enter(core.web.host(), &owner).map_err(|t| match t {
        Trouble::Refused => Error("Backblaze ne reconnaît pas cette clé. Vérifie que les deux lignes sont entières.".into()),
        Trouble::Away => Error("Backblaze ne répond pas. Ce PC est-il relié à internet ?".into()),
        t => t.into(),
    })?;
    if !s.is_enough() {
        return Err("Cette clé est trop limitée. Crées-en une autre, en laissant « All » et « Read and Write ».".into());
    }
    stop(core);
    // Le même nom à chaque fois : se relier retrouve ce qui est déjà en ligne.
    let name = format!("platine-{}", phone::identity(core)?);
    let bucket = s.bucket(&name)?;
    // Ce qu'un ancien PC a laissé là. Ne pas réussir à le savoir n'empêche pas de se relier.
    let mut others = vec![];
    for (id, name) in s.others(&name).unwrap_or_default() {
        let space = elsewhere(&s.files, &owner, &name);
        let bytes = patient(|| space.list()).unwrap_or_default().iter().filter(|f| is_ours(&f.name)).map(|f| f.size).sum();
        if bytes > 0 {
            others.push(Other { id, name, bytes });
        }
    }
    for k in s.our_keys(&bucket)?.iter().filter(|k| **k != owner.id) {
        s.delete_key(k)?;
    }
    let shared = !s.makes_keys();
    let key = if shared { owner.clone() } else { s.create_key("platine-pc", &bucket, true)? };
    let place = Place { region: b2::region(&s.files), url: s.files.clone(), bucket: name };
    let space = Space { agent: s3::agent(&place.url), place: place.clone(), key: key.clone() };
    let stored = patient(|| space.list())?;
    {
        let mut db = core.db.lock();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM web", [])?;
        tx.execute("UPDATE devices SET web = NULL", [])?;
        for f in stored.iter().filter(|f| f.latest && is_ours(&f.name)) {
            let track: Option<i64> = f.name.strip_prefix("morceaux/").and_then(|n| n.split('-').next()).and_then(|n| n.parse().ok());
            tx.execute("INSERT OR REPLACE INTO web (name, version, size, track) VALUES (?1, ?2, ?3, (SELECT id FROM tracks WHERE id = ?4))", params![f.name, f.version, f.size as i64, track])?;
        }
        tx.commit()?;
    }
    save(core, Some(Account { tag: proof::hex(&proof::random::<6>()), owner, place, bucket, key, shared, paused: false, revoked: vec![], others }))?;
    start(core);
    Ok(())
}

fn is_ours(name: &str) -> bool {
    OURS.iter().any(|o| name.starts_with(o))
}

/// Un autre espace du même compte, ouvert avec la clé de la personne.
fn elsewhere(files: &str, owner: &Key, bucket: &str) -> Space {
    Space { agent: s3::agent(files), place: Place { region: b2::region(files), url: files.into(), bucket: bucket.into() }, key: owner.clone() }
}

/// Efface ce qu'un ancien Platine avait mis sur ce compte, fichier par fichier : la place est rendue tout de suite. La copie de ce PC n'est pas touchée.
pub fn clean(core: &Arc<Core>) -> Res<()> {
    let a = core.web.account.lock().clone();
    let Some(a) = a.filter(|a| !a.others.is_empty()) else { return Ok(()) };
    if core.web.cleaning.swap(true, Relaxed) {
        return Ok(());
    }
    let shared = core.clone();
    let started = std::thread::Builder::new().name("ménage".into()).spawn(move || {
        for o in &a.others {
            let space = elsewhere(&a.place.url, &a.owner, &o.name);
            let gone = space.list().and_then(|all| all.iter().filter(|f| is_ours(&f.name)).try_for_each(|f| space.delete(&f.name, &f.version)));
            let b = shared.web.account.lock().clone();
            if let (Ok(()), Some(mut b)) = (gone, b) {
                b.others.retain(|x| x.id != o.id);
                let _ = save(&shared, Some(b));
                // La place rendue sert aussitôt.
                shared.web.touch();
            }
        }
        shared.web.cleaning.store(false, Relaxed);
    });
    if started.is_err() {
        core.web.cleaning.store(false, Relaxed);
    }
    Ok(())
}

pub fn pause(core: &Arc<Core>, on: bool) -> Res<()> {
    let a = core.web.account.lock().clone();
    let Some(mut a) = a else { return Ok(()) };
    a.paused = on;
    save(core, Some(a))?;
    if on {
        stop(core);
    } else {
        start(core);
    }
    Ok(())
}

/// Au lancement : l'envoi reprend où il en était.
pub fn resume(core: &Arc<Core>) {
    if is_on(core) {
        start(core);
    }
}

pub fn stop(core: &Core) {
    core.web.turn.fetch_add(1, Relaxed);
    *core.web.progress.lock() = Progress::default();
}

/// Efface la copie en ligne et oublie Backblaze. Rend faux si la clé ne marchait déjà plus : Platine n'a alors rien pu effacer.
pub fn forget(core: &Arc<Core>) -> Res<bool> {
    let a = core.web.account.lock().clone();
    let Some(a) = a else { return Ok(true) };
    let erased = match b2::enter(core.web.host(), &a.owner) {
        Ok(s) => {
            stop(core);
            s.empty(&a.bucket, &OURS)?;
            for k in s.our_keys(&a.bucket)?.iter().filter(|k| **k != a.owner.id) {
                s.delete_key(k)?;
            }
            true
        }
        Err(Trouble::Refused) => false,
        Err(Trouble::Away) => return Err("Backblaze ne répond pas. Réessaie quand internet sera revenu.".into()),
        Err(t) => return Err(t.into()),
    };
    stop(core);
    save(core, None)?;
    let db = core.db.lock();
    db.execute("DELETE FROM web", [])?;
    db.execute("UPDATE devices SET web = NULL", [])?;
    Ok(erased)
}

// --- Les iPhone

/// Ce qu'il faut à cet iPhone pour lire la copie, chiffré pour lui seul.
pub fn pass(core: &Core, device: &str) -> Res<String> {
    let a = core.web.account.lock().clone().ok_or("Ta musique n'est pas encore en ligne.")?;
    let _one = core.web.making.lock();
    let (key, sealed): (proof::Key, Option<Vec<u8>>) = core.db.lock().query_row("SELECT key, web FROM devices WHERE id = ?", [device], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let known = sealed.and_then(|s| core.vault.unseal(&s)).and_then(|t| serde_json::from_slice::<Key>(&t).ok());
    let k = match known {
        Some(k) => k,
        None if a.shared => a.key,
        None => {
            let k = b2::enter(core.web.host(), &a.owner)?.create_key("platine-iphone", &a.bucket, false)?;
            let sealed = core.vault.seal(&serde_json::to_vec(&k)?).ok_or("Windows n'a pas pu protéger la clé.")?;
            core.db.lock().execute("UPDATE devices SET web = ? WHERE id = ?", params![sealed, device])?;
            k
        }
    };
    let text = json!({ "tag": a.tag, "url": a.place.url, "region": a.place.region, "bucket": a.place.bucket, "id": k.id, "secret": k.secret });
    Ok(proof::hide(&key, text.to_string().as_bytes()))
}

/// Cet iPhone n'a plus le droit d'écouter, en ligne non plus. Sans internet, sa clé sera retirée plus tard.
pub fn revoke(core: &Arc<Core>, device: &str) -> Res<()> {
    let sealed: Option<Vec<u8>> = core.db.lock().query_row("SELECT web FROM devices WHERE id = ?", [device], |r| r.get(0)).optional()?.flatten();
    let Some(k) = sealed.and_then(|s| core.vault.unseal(&s)).and_then(|t| serde_json::from_slice::<Key>(&t).ok()) else { return Ok(()) };
    let a = core.web.account.lock().clone();
    let Some(mut a) = a else { return Ok(()) };
    a.revoked.push(k.id);
    save(core, Some(a))?;
    let core = core.clone();
    std::thread::spawn(move || drop(revoke_all(&core)));
    Ok(())
}

fn revoke_all(core: &Core) -> Result<(), Trouble> {
    let a = core.web.account.lock().clone();
    let Some(a) = a.filter(|a| !a.revoked.is_empty()) else { return Ok(()) };
    let s = b2::enter(core.web.host(), &a.owner)?;
    for k in &a.revoked {
        s.delete_key(k)?;
    }
    let b = core.web.account.lock().clone();
    if let Some(mut b) = b {
        b.revoked.retain(|k| !a.revoked.contains(k));
        let _ = save(core, Some(b));
    }
    Ok(())
}

// --- L'envoi

impl From<Error> for Trouble {
    fn from(e: Error) -> Self {
        Trouble::Other(e.0)
    }
}
impl From<rusqlite::Error> for Trouble {
    fn from(e: rusqlite::Error) -> Self {
        Error::from(e).into()
    }
}

/// Un fichier à mettre en ligne.
struct Item {
    name: String,
    size: u64,
    from: PathBuf,
    track: Option<i64>,
    kind: &'static str,
}

struct Plan {
    send: Vec<Item>,
    /// Ce qui ne sert plus : nom et version.
    drop: Vec<(String, String)>,
    /// Il faut d'abord faire de la place.
    tight: bool,
}

/// Ce qui a changé depuis la dernière fois, sans regarder quoi.
fn seen(core: &Core) -> (u64, u64) {
    (core.scan.changes(), core.web.touched.load(Relaxed))
}

/// Le nom d'un morceau en ligne. Il change avec le fichier : un morceau corrigé se renvoie tout seul.
fn name_of(id: i64, size: i64, modified: i64, kind: &str) -> String {
    format!("morceaux/{id}-{}.{kind}", &proof::digest(format!("{size}:{modified}").as_bytes())[..8])
}

/// Décide de ce qui doit être en ligne : les favoris d'abord, puis les playlists, ce qui y est déjà, et enfin le plus écouté.
fn plan(core: &Core) -> Res<Plan> {
    struct Row {
        id: i64,
        path: PathBuf,
        size: i64,
        modified: i64,
        picture: Option<String>,
        rank: (u8, Reverse<i64>, Reverse<i64>),
    }
    struct There {
        version: String,
        size: u64,
        /// Son fichier est sur un disque débranché : il sert encore, tant qu'il y a de la place.
        asleep: bool,
    }
    let (mut rows, there) = {
        let db = core.db.lock();
        let rows: Vec<Row> = db
            .prepare(
                "SELECT t.id, path, t.size, modified, picture, f.added, EXISTS (SELECT 1 FROM playlist_tracks p WHERE p.track = t.id), w.name IS NOT NULL, plays, t.added
                 FROM tracks t LEFT JOIN favorites f ON f.track = t.id LEFT JOIN web w ON w.track = t.id WHERE absent = 0 AND refused IS NULL",
            )?
            .query_map([], |r| {
                let (loved, listed, online): (Option<i64>, bool, bool) = (r.get(5)?, r.get(6)?, r.get(7)?);
                let class = if loved.is_some() { 0 } else if listed { 1 } else if online { 2 } else { 3 };
                let first = loved.map_or_else(|| r.get(8), Ok)?;
                Ok(Row { id: r.get(0)?, path: r.get::<_, String>(1)?.into(), size: r.get(2)?, modified: r.get(3)?, picture: r.get(4)?, rank: (class, Reverse(first), Reverse(r.get(9)?)) })
            })?
            .collect::<Result<_, _>>()?;
        let there: HashMap<String, There> = db
            .prepare("SELECT w.name, w.version, w.size, t.absent = 1 AND t.folder IN (SELECT path FROM folders) FROM web w LEFT JOIN tracks t ON t.id = w.track")?
            .query_map([], |r| Ok((r.get(0)?, There { version: r.get(1)?, size: r.get::<_, i64>(2)? as u64, asleep: r.get::<_, Option<bool>>(3)?.unwrap_or(false) })))?
            .collect::<Result<_, _>>()?;
        (rows, there)
    };
    rows.sort_by_key(|r| (r.rank, r.id));
    let mut skipped = core.web.skipped.lock();
    skipped.retain(|_, t| t.elapsed() < SKIPPED);

    let mut wanted: HashSet<String> = HashSet::from([LIBRARY.into()]);
    let mut send = vec![];
    let room = core.web.room().saturating_sub(others(core));
    let (mut used, mut done, mut total, mut left) = (there.get(LIBRARY).map_or(0, |f| f.size), 0, 0, 0);
    for r in rows {
        let kind = tags::extension(&r.path);
        let name = name_of(r.id, r.size, r.modified, &kind);
        if skipped.contains_key(&name) {
            continue;
        }
        // Ses deux pochettes, si un autre morceau ne les a pas déjà demandées.
        let covers = [true, false].into_iter().filter_map(|big| {
            let p = r.picture.as_deref()?;
            let name = format!("pochettes/{p}{}.jpg", if big { "" } else { "-p" });
            let from = core.pictures.place(p, big)?;
            let size = there.get(&name).map_or_else(|| from.metadata().ok().map(|m| m.len()), |f| Some(f.size))?;
            (!wanted.contains(&name)).then_some(Item { name, size, from, track: None, kind: "image/jpeg" })
        });
        let mime = tags::PLAYED.iter().find(|(e, _)| *e == kind).map_or("application/octet-stream", |(_, m)| m);
        let all: Vec<Item> = covers.chain([Item { name: name.clone(), size: r.size as u64, from: r.path.clone(), track: Some(r.id), kind: mime }]).collect();
        let cost: u64 = all.iter().map(|i| i.size).sum();
        if used + cost > room {
            left += 1;
            continue;
        }
        used += cost;
        total += 1;
        done += usize::from(there.contains_key(&name));
        for i in all {
            wanted.insert(i.name.clone());
            if !there.contains_key(&i.name) {
                send.push(i);
            }
        }
    }
    let extra: u64 = there.iter().filter(|(n, _)| !wanted.contains(*n)).map(|(_, f)| f.size).sum();
    let tight = used + extra > room;
    let drop = there.iter().filter(|(n, f)| !wanted.contains(*n) && (tight || !f.asleep)).map(|(n, f)| (n.clone(), f.version.clone())).collect();
    let mut p = core.web.progress.lock();
    (p.done, p.total, p.left) = (done, total, left);
    p.ahead = send.iter().map(|i| i.size).sum();
    Ok(Plan { send, drop, tight })
}

/// Lit un fichier en comptant, et s'arrête net si l'envoi ne sert plus.
struct Counted<'a> {
    from: File,
    core: &'a Core,
    turn: u64,
}
impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.core.web.is(self.turn) {
            return Err(io::Error::other("arrêté"));
        }
        let n = self.from.read(buf)?;
        let mut p = self.core.web.progress.lock();
        p.sent += n as u64;
        p.ahead = p.ahead.saturating_sub(n as u64);
        Ok(n)
    }
}

/// Se souvient qu'un fichier est en ligne. Rend la version qu'il remplace.
fn record(core: &Core, name: &str, version: &str, size: u64, track: Option<i64>) -> Res<Option<String>> {
    let mut db = core.db.lock();
    let tx = db.transaction()?;
    let before = tx.query_row("SELECT version FROM web WHERE name = ?", [name], |r| r.get(0)).optional()?;
    // L'ancien fichier d'un morceau corrigé n'est plus à personne : il s'en ira.
    tx.execute("UPDATE web SET track = NULL WHERE track = ?1 AND name <> ?2", params![track, name])?;
    tx.execute("INSERT OR REPLACE INTO web (name, version, size, track) VALUES (?, ?, ?, ?)", params![name, version, size as i64, track])?;
    tx.commit()?;
    Ok(before)
}

/// Met la bibliothèque en ligne, si elle a changé : titres, playlists, et où trouver chaque morceau.
fn publish(core: &Core, space: &Space, urgent: bool) -> Result<(), Trouble> {
    let Some(mut last) = core.web.published.try_lock() else { return Ok(()) };
    if !urgent && last.as_ref().is_some_and(|(_, t)| t.elapsed() < CALM) {
        return Ok(());
    }
    let print = proof::digest(library::for_phone(core, None)?.as_bytes());
    if last.as_ref().is_some_and(|(p, _)| *p == print) {
        return Ok(());
    }
    let mut out = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
    let text = library::for_phone(core, Some(now()))?;
    let body = out.write_all(text.as_bytes()).and_then(|()| out.finish()).map_err(Error::from)?;
    let version = space.put(LIBRARY, "application/octet-stream", body.len() as u64, &body[..])?;
    *last = Some((print, Instant::now()));
    if let Some(old) = record(core, LIBRARY, &version, body.len() as u64, None)?.filter(|v| *v != version && !v.is_empty()) {
        let _ = space.delete(LIBRARY, &old);
    }
    Ok(())
}

/// Envoie ce qui manque. S'arrête avant la fin si la bibliothèque change : il y a peut-être plus pressé.
fn send(core: &Core, turn: u64, space: &Space, items: &[Item], before: (u64, u64)) -> Result<(), Trouble> {
    let next = AtomicUsize::new(0);
    let trouble = Mutex::new(None);
    /// Un morceau que l'hébergeur ne veut pas n'arrête pas les autres. Plusieurs de suite, si : il se passe autre chose.
    const ODD: usize = 3;
    let odd = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..HANDS {
            s.spawn(|| loop {
                let at = next.fetch_add(1, Relaxed);
                let Some(i) = items.get(at) else { break };
                if !core.web.is(turn) || trouble.lock().is_some() || (at >= HANDS && (seen(core) != before || core.web.wait().is_some())) {
                    break;
                }
                // Déplacé ou modifié depuis le dernier parcours : le prochain le retrouvera.
                let Some(from) = File::open(&i.from).ok().filter(|f| f.metadata().is_ok_and(|m| m.len() == i.size)) else {
                    core.web.skipped.lock().insert(i.name.clone(), Instant::now());
                    continue;
                };
                let done = space.put(&i.name, i.kind, i.size, Counted { from, core, turn }).and_then(|version| {
                    record(core, &i.name, &version, i.size, i.track)?;
                    let mut p = core.web.progress.lock();
                    p.done += usize::from(i.track.is_some());
                    drop(p);
                    publish(core, space, false)
                });
                match done {
                    Ok(()) if i.track.is_some() => odd.store(0, Relaxed),
                    Ok(()) => {}
                    Err(Trouble::Other(_)) if core.web.is(turn) && odd.fetch_add(1, Relaxed) + 1 < ODD => drop(core.web.skipped.lock().insert(i.name.clone(), Instant::now())),
                    Err(t) => {
                        *trouble.lock() = Some(if core.web.is(turn) { t } else { Trouble::Stopped });
                        break;
                    }
                }
            });
        }
    });
    trouble.into_inner().map_or(Ok(()), Err)
}

/// Un tour complet : tout ce qui doit être en ligne y est, et rien d'autre.
fn round(core: &Core, turn: u64, space: &Space) -> Result<(), Trouble> {
    revoke_all(core)?;
    loop {
        if !core.web.is(turn) {
            return Err(Trouble::Stopped);
        }
        let wait = core.web.wait();
        core.web.progress.lock().wait = wait;
        let before = seen(core);
        let plan = plan(core)?;
        let more = !plan.send.is_empty();
        {
            let mut p = core.web.progress.lock();
            p.error = None;
            if more && !p.sending {
                (p.sent, p.since) = (0, Some(Instant::now()));
            }
            p.sending = more;
        }
        if wait.is_some() && more {
            return Ok(());
        }
        publish(core, space, !more)?;
        if plan.tight || !more {
            for (name, version) in &plan.drop {
                space.delete(name, version)?;
                core.db.lock().execute("DELETE FROM web WHERE name = ?", [name])?;
            }
        }
        if !more {
            // Ce qui vient de partir ne doit plus être annoncé.
            return if plan.drop.is_empty() { Ok(()) } else { publish(core, space, true) };
        }
        send(core, turn, space, &plan.send, before)?;
    }
}

fn start(core: &Arc<Core>) {
    let turn = core.web.turn.fetch_add(1, Relaxed) + 1;
    let Some((place, key)) = core.web.account.lock().as_ref().map(|a| (a.place.clone(), a.key.clone())) else { return };
    *core.web.progress.lock() = Progress::default();
    // La bibliothèque repart une fois à chaque départ : une clé qui ne marche plus se voit tout de suite.
    *core.web.published.lock() = None;
    let space = Space { agent: s3::agent(&place.url), place, key };
    let weak = Arc::downgrade(core);
    let _ = std::thread::Builder::new().name("web".into()).spawn(move || {
        let (mut last, mut next, mut failures) = (None, Instant::now(), 0);
        while let Some(core) = weak.upgrade().filter(|c| c.web.is(turn)) {
            let now = seen(&core);
            if Instant::now() >= next || (failures == 0 && last.is_some_and(|(s, t): (_, Instant)| s != now && t.elapsed() > CALM)) {
                let minutes = match round(&core, turn, &space) {
                    Ok(()) => {
                        failures = 0;
                        // Un jeu, une connexion limitée : on regarde souvent si c'est fini.
                        if core.web.progress.lock().wait.is_some() { 0.25 } else { 10.0 }
                    }
                    Err(Trouble::Stopped) => break,
                    Err(t) => {
                        failures += 1;
                        let minutes = if t == Trouble::Away { [0.1, 0.25, 1.0, 5.0][failures.min(4) - 1] } else { 60.0 };
                        core.web.progress.lock().error = Some(t);
                        minutes
                    }
                };
                last = Some((now, Instant::now()));
                next = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
            }
            drop(core);
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Écouter de la musique note sa place toutes les cinq secondes : la copie en ligne n'a pas à tout revérifier pour cela.
    #[test]
    fn only_what_counts_wakes_it() {
        let tmp = tempfile::tempdir().unwrap();
        let core = Core::open(tmp.path()).unwrap();
        let before = seen(&core);
        core.call("set_note", &json!({ "key": "place", "value": { "at": 12 } })).unwrap();
        core.call("library", &json!({})).unwrap();
        assert_eq!(seen(&core), before);
        core.call("create_playlist", &json!({ "name": "Route", "tracks": [] })).unwrap();
        assert_ne!(seen(&core), before);
    }
}
