//! Ajouter un son depuis un lien YouTube : le récupérer, le convertir en MP3, et le ranger avec le reste de la musique.
//! Platine n'y arrive pas seul : il se sert d'outils libres, pris sur leur page officielle (voir `tools.rs`).
//! Un fichier déjà là n'est jamais remplacé.
mod sound;
mod tools;
mod what;

use crate::{
    error::{is_full, Res},
    github::Missed,
    library,
    news::BUSY,
    pictures, scan, Core, Error,
};
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    picture::{MimeType, Picture, PictureType},
    tag::{Accessor, ItemKey, Tag, TagType},
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc, Arc, OnceLock,
    },
    time::{Duration, Instant},
};
use what::{Target, What};

/// Là où ces sons se rangent, dans le premier dossier de musique.
const SHELF: &str = "YouTube";
/// Une liste entière s'ajoute d'un coup, mais pas une liste sans fin.
const MANY: usize = 200;
/// Au-delà, ce n'est plus un morceau.
const LONGEST: u32 = 6 * 3600;
/// Sans un mot pendant ce temps, l'outil ne finira plus.
const SILENCE: Duration = Duration::from_secs(4 * 60);
/// Entre deux sons d'une liste : sans cette pause, YouTube finit par se méfier, et ne donne plus rien pendant une heure.
const BREATH: Duration = Duration::from_secs(6);
const WATCH: &str = "https://www.youtube.com/watch?v=";

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum Step {
    Waiting,
    Tools,
    Looking,
    Coming,
    Turning,
    Done,
    Failed,
}

#[derive(Serialize, Clone)]
struct Job {
    id: u64,
    #[serde(skip)]
    target: Target,
    title: Option<String>,
    step: Step,
    /// Où en est cette étape, de 0 à 1.
    part: f32,
    error: Option<String>,
    /// Le morceau, une fois dans la bibliothèque.
    track: Option<i64>,
    /// Vrai s'il y était déjà.
    known: bool,
    /// La liste dont il vient.
    list: Option<u64>,
    /// Vrai si son échec arrête aussi tous ceux qui attendaient.
    halt: bool,
    #[serde(skip)]
    stop: Arc<AtomicBool>,
    #[serde(skip)]
    ended: Option<Instant>,
}

#[derive(Default)]
pub struct Links {
    jobs: Mutex<Vec<Job>>,
    working: Mutex<bool>,
    last: AtomicU64,
    dir: OnceLock<PathBuf>,
    /// Pour les essais : une autre adresse que YouTube, et parfois un autre outil.
    other: OnceLock<(Option<PathBuf>, String)>,
}

enum Trouble {
    Stopped,
    Say(String),
    /// Les suivants échoueraient pareil : autant s'arrêter là.
    Halt(String),
    /// YouTube a sans doute changé : un outil plus récent y arrivera peut-être.
    Stale(String),
}
impl From<Error> for Trouble {
    fn from(e: Error) -> Self {
        Trouble::Say(e.0)
    }
}
impl From<std::io::Error> for Trouble {
    fn from(e: std::io::Error) -> Self {
        Error::from(e).into()
    }
}

impl Links {
    pub fn new(dir: &Path) -> Self {
        let l = Self::default();
        let _ = l.dir.set(dir.into());
        // Ce qu'un arrêt brutal aurait laissé.
        let _ = fs::remove_dir_all(l.room());
        l
    }
    fn dir(&self) -> &Path {
        self.dir.get().map_or(Path::new("."), |d| d)
    }
    /// Là où un son attend d'être prêt.
    fn room(&self) -> PathBuf {
        self.dir().join("liens")
    }
    fn tools(&self) -> PathBuf {
        self.dir().join("outils")
    }
    pub fn use_other(&self, tool: Option<&Path>, url: &str) {
        let _ = self.other.set((tool.map(Into::into), url.into()));
    }
    fn fake(&self) -> Option<&PathBuf> {
        self.other.get().and_then(|o| o.0.as_ref())
    }
    fn set(&self, id: u64, f: impl FnOnce(&mut Job)) {
        if let Some(j) = self.jobs.lock().iter_mut().find(|j| j.id == id) {
            f(j);
        }
    }
    fn step(&self, id: u64, step: Step, part: f32) {
        self.set(id, |j| (j.step, j.part) = (step, part.clamp(0.0, 1.0)));
    }
}

/// Vrai tant qu'un son arrive.
pub fn is_busy(core: &Core) -> bool {
    *core.links.working.lock()
}

/// Le premier dossier de musique qui est là.
fn folder(core: &Core) -> Res<PathBuf> {
    let missing = core.scan.missing.lock().clone();
    let all: Vec<String> = core.db.lock().prepare("SELECT path FROM folders ORDER BY added, rowid")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    all.into_iter().filter(|f| !missing.contains(f)).map(PathBuf::from).find(|f| f.is_dir()).ok_or_else(|| "Il faut d'abord un dossier de musique : c'est là que Platine rangera ce son.".into())
}

pub fn status(core: &Core) -> Res<Value> {
    let folder = folder(core).ok().map(|f| f.join(SHELF));
    let mut jobs = core.links.jobs.lock();
    jobs.retain(|j| j.ended.is_none_or(|t| t.elapsed() < Duration::from_secs(120)));
    Ok(json!({ "jobs": *jobs, "folder": folder, "tools": core.links.fake().is_some() || tools::are_here(&core.links.tools()) }))
}

pub fn add(core: &Arc<Core>, text: &str) -> Res<u64> {
    let target = what::parse(text).ok_or("Ce n'est pas le lien d'une vidéo YouTube.")?;
    folder(core)?;
    let id = push(core, target, None, None);
    wake(core);
    Ok(id)
}

/// Arrête ce son, ou tous.
pub fn stop(core: &Core, id: Option<u64>) {
    for j in core.links.jobs.lock().iter_mut().filter(|j| j.ended.is_none() && id.is_none_or(|id| j.id == id)) {
        j.stop.store(true, Relaxed);
        if j.step == Step::Waiting {
            (j.step, j.ended) = (Step::Failed, Some(Instant::now()));
        }
    }
}

fn push(core: &Core, target: Target, title: Option<String>, list: Option<u64>) -> u64 {
    let id = core.links.last.fetch_add(1, Relaxed) + 1;
    core.links.jobs.lock().push(Job { id, target, title, step: Step::Waiting, part: 0.0, error: None, track: None, known: false, list, halt: false, stop: Default::default(), ended: None });
    id
}

/// Le prochain à venir. Un lien donné seul passe devant ceux d'une longue liste.
fn next(core: &Core) -> Option<Job> {
    let jobs = core.links.jobs.lock();
    let mut waiting = jobs.iter().filter(|j| j.step == Step::Waiting);
    let first = waiting.next()?;
    Some(if first.list.is_none() { first } else { waiting.find(|j| j.list.is_none()).unwrap_or(first) }.clone())
}

/// Un son à la fois : la connexion de la maison sert aussi à autre chose.
fn wake(core: &Arc<Core>) {
    let mut working = core.links.working.lock();
    if *working {
        return;
    }
    let shared = core.clone();
    *working = std::thread::Builder::new()
        .name("liens".into())
        .spawn(move || loop {
            let job = {
                let mut working = shared.links.working.lock();
                let Some(j) = next(&shared) else {
                    *working = false;
                    break;
                };
                j
            };
            let r = catch_unwind(AssertUnwindSafe(|| work(&shared, &job))).unwrap_or_else(|_| Err(Trouble::Say("Platine a trébuché sur ce lien.".into())));
            let _ = fs::remove_dir_all(shared.links.room());
            let asked = !matches!(r, Ok((_, true)) | Err(Trouble::Stopped));
            finish(&shared, job.id, r);
            let start = Instant::now();
            while asked && shared.links.other.get().is_none() && start.elapsed() < BREATH && next(&shared).is_some_and(|j| j.list.is_some()) {
                std::thread::sleep(Duration::from_millis(200));
            }
        })
        .is_ok();
}

/// Note comment ce son a fini. Une panne qui attend aussi les suivants les arrête tous, et le dit une seule fois.
fn finish(core: &Core, id: u64, r: Result<(Option<i64>, bool), Trouble>) {
    let mut jobs = core.links.jobs.lock();
    let mut left = 0;
    if matches!(r, Err(Trouble::Halt(_))) {
        for j in jobs.iter_mut().filter(|j| j.step == Step::Waiting) {
            (j.step, j.ended) = (Step::Failed, Some(Instant::now()));
            left += 1;
        }
    }
    let Some(j) = jobs.iter_mut().find(|j| j.id == id) else { return };
    j.ended = Some(Instant::now());
    match r {
        Ok((track, known)) => (j.step, j.part, j.track, j.known) = (Step::Done, 1.0, track, known),
        Err(Trouble::Stopped) => j.step = Step::Failed,
        Err(Trouble::Say(why) | Trouble::Stale(why)) => (j.step, j.error) = (Step::Failed, Some(why)),
        Err(Trouble::Halt(why)) => {
            let why = if left > 0 { format!("{why} Avec le même lien, Platine reprendra là où il en était.") } else { why };
            (j.step, j.error, j.halt) = (Step::Failed, Some(why), true);
        }
    }
}

/// D'un lien à un morceau de la bibliothèque. Rend son numéro, et s'il y était déjà.
fn work(core: &Arc<Core>, job: &Job) -> Result<(Option<i64>, bool), Trouble> {
    if let Target::Video(v) = &job.target {
        if let Some(t) = already(core, v) {
            return Ok((Some(t), true));
        }
    }
    let links = &core.links;
    let mut again = false;
    loop {
        let (tools, fresh) = match links.fake() {
            Some(tool) => (tools::Tools { reader: tool.clone(), deno: None }, false),
            None => {
                links.step(job.id, Step::Tools, 0.0);
                tools::ready(&links.tools(), again, &mut |p| {
                    links.step(job.id, Step::Tools, p);
                    !job.stop.load(Relaxed)
                })
                .map_err(|m| match m {
                    Missed::Stopped => Trouble::Stopped,
                    Missed::Away => Trouble::Halt("Les outils pour lire YouTube ne sont pas arrivés. Ce PC est-il relié à internet ?".into()),
                    Missed::Busy => Trouble::Halt(BUSY.into()),
                    Missed::Spoiled => Trouble::Halt("Les outils pour lire YouTube sont arrivés abîmés. Réessaie.".into()),
                    Missed::Disk => Trouble::Halt("Il n'y a plus de place sur ce PC.".into()),
                    Missed::Barred => Trouble::Halt("Un antivirus a sans doute bloqué l'outil qui lit YouTube. Autorise « yt-dlp », puis réessaie.".into()),
                })?
            }
        };
        let r = match &job.target {
            Target::List(list) => expand(core, job, &tools, list).map(|()| (None, false)),
            Target::Video(video) => bring(core, job, &tools, video).map(|f| {
                let track = track_of(core, &f, Duration::from_secs(60));
                let _ = keep(core, video, Kept { file: f.to_string_lossy().into_owned(), track });
                (track, false)
            }),
        };
        match r {
            // L'outil date peut-être : s'il en existe un plus récent, il a droit à un essai.
            Err(Trouble::Stale(why)) if !again && links.fake().is_none() => {
                again = true;
                if !fresh && tools::ready(&links.tools(), true, &mut |_| true).is_ok_and(|(_, fresh)| fresh) {
                    continue;
                }
                return Err(Trouble::Say(why));
            }
            r => return r,
        }
    }
}

/// Une liste devient autant de sons, à la suite.
fn expand(core: &Arc<Core>, job: &Job, tools: &tools::Tools, list: &str) -> Result<(), Trouble> {
    core.links.step(job.id, Step::Looking, 0.0);
    let mut found = vec![];
    let many = MANY.to_string();
    run(tools, core.links.dir(), &["--flat-playlist", "--playlist-end", &many, "--print", "PLATINE-LISTE|%(.{id,title})j", "--", &format!("https://www.youtube.com/playlist?list={list}")], &job.stop, |line| {
        if let Some(v) = line.strip_prefix("PLATINE-LISTE|").and_then(|t| serde_json::from_str::<Value>(t).ok()) {
            if let Some(t @ Target::Video(_)) = v["id"].as_str().and_then(|id| what::parse(&format!("youtu.be/{id}"))) {
                found.push((t, v["title"].as_str().map(what::clean)));
            }
        }
    })
    .map_err(|e| if let Trouble::Say(_) = e { Trouble::Say("Cette liste n'existe plus, ou elle est privée.".into()) } else { e })?;
    if found.is_empty() {
        return Err(Trouble::Say("Cette liste est vide, ou privée.".into()));
    }
    for (t, title) in found {
        push(core, t, title, Some(job.id));
    }
    // La liste elle-même n'est pas un son : elle laisse la place à ce qu'elle contient.
    core.links.jobs.lock().retain(|j| j.id != job.id);
    Ok(())
}

fn bring(core: &Arc<Core>, job: &Job, tools: &tools::Tools, video: &str) -> Result<PathBuf, Trouble> {
    let links = &core.links;
    let (id, room) = (job.id, links.room());
    let _ = fs::remove_dir_all(&room);
    fs::create_dir_all(&room)?;
    links.step(id, Step::Looking, 0.0);
    let url = format!("{}{video}", links.other.get().map_or(WATCH, |o| &o.1));
    let (mut about, mut file) = (Value::Null, None::<PathBuf>);
    let (home, limit) = (room.to_string_lossy().into_owned(), format!("!is_live & duration <? {LONGEST}"));
    let args = [
        "--no-playlist", "--no-mtime", "--progress", "--newline", "--fixup", "never", "--write-thumbnail", "--max-filesize", "700M", "--match-filters", &limit,
        // Le son seul, dans le format qui se convertit le mieux ; à défaut, celui d'une petite vidéo.
        "-f", "ba[acodec^=mp4a.40.2][protocol^=http]/ba[acodec^=mp4a.40.2]/b[acodec^=mp4a.40.2][height<=?480]/ba[acodec^=mp4a]/b[acodec^=mp4a][height<=?480]/b[acodec^=mp4a]/ba[ext=m4a]/b[ext=mp4]/b[ext=m4a]",
        "--progress-template", "download:PLATINE-PART|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s",
        "--print", "before_dl:PLATINE-INFO|%(.{title,channel,uploader,track,artist,artists,album,release_year,duration})j",
        "--print", "after_move:PLATINE-FICHIER|%(filepath)j",
        "-P", &home, "-o", "son.%(ext)s", "--", &url,
    ];
    run(tools, links.dir(), &args, &job.stop, |line| {
        if let Some(t) = line.strip_prefix("PLATINE-PART|") {
            let n: Vec<f64> = t.split('|').map(|n| n.trim().parse().unwrap_or(0.0)).collect();
            let whole = n.iter().skip(1).copied().find(|w| *w > 0.0).unwrap_or(0.0);
            links.step(id, Step::Coming, if whole > 0.0 { (n[0] / whole) as f32 } else { 0.0 });
        } else if let Some(v) = line.strip_prefix("PLATINE-INFO|").and_then(|t| serde_json::from_str::<Value>(t).ok()) {
            links.set(id, |j| j.title = Some(what::read(&v).title));
            about = v;
        } else if let Some(Value::String(f)) = line.strip_prefix("PLATINE-FICHIER|").and_then(|t| serde_json::from_str(t).ok()) {
            file = Some(f.into());
        }
    })?;
    let Some(file) = file.filter(|f| f.is_file()) else {
        return Err(Trouble::Say("Platine ne prend ni les directs, ni les vidéos de plus de six heures.".into()));
    };

    let (mut what, long) = (what::read(&about), about["duration"].as_f64().unwrap_or(0.0).max(1.0));
    if what.title.is_empty() {
        what.title = format!("Vidéo {video}");
    }
    let mp3 = room.join("fini.mp3");
    sound::to_mp3(&file, &mp3, &mut |s| {
        links.step(id, Step::Turning, (s / long) as f32);
        !job.stop.load(Relaxed)
    })
    .map_err(|e| if job.stop.load(Relaxed) { Trouble::Stopped } else { e.into() })?;
    let image = ["webp", "jpg", "jpeg", "png"].iter().find_map(|e| fs::read(room.join(format!("son.{e}"))).ok()).and_then(|b| pictures::square(&b));
    label(&mp3, &what, image, &format!("{WATCH}{video}"))?;
    let to = shelve(&mp3, &folder(core)?.join(SHELF), &what::file_name(&what))?;
    keep(core, video, Kept { file: to.to_string_lossy().into_owned(), track: None })?;
    scan::start(core);
    Ok(to)
}

/// Un son venu d'un lien : où il a été rangé, et son numéro dans la bibliothèque, qui le suit s'il est déplacé ou renommé.
#[derive(Serialize, Deserialize)]
struct Kept {
    file: String,
    track: Option<i64>,
}

/// Ceux qui sont déjà venus : le même lien, ou la même liste un mois plus tard, ne fait pas deux morceaux.
fn kept(core: &Core) -> HashMap<String, Kept> {
    library::get_note(core, "links").ok().flatten().and_then(|n| serde_json::from_value(n.0).ok()).unwrap_or_default()
}
fn keep(core: &Core, video: &str, k: Kept) -> Res<()> {
    let mut all = kept(core);
    all.insert(video.into(), k);
    library::set_note(core, "links", &library::Note(json!(all)))
}
/// Son morceau, s'il est encore dans la bibliothèque. Effacé, ou son dossier retiré de Platine : la personne a le droit de le redemander.
fn already(core: &Core, video: &str) -> Option<i64> {
    let k = kept(core).remove(video)?;
    let file = PathBuf::from(&k.file);
    // À sa place, et peut-être pas encore vu.
    if file.is_file() {
        if let Some(t) = track_of(core, &file, Duration::from_secs(2)) {
            return Some(t);
        }
    }
    let moved: String = core.db.lock().query_row("SELECT path FROM tracks WHERE id = ? AND absent = 0 AND refused IS NULL", [k.track?], |r| r.get(0)).ok()?;
    Path::new(&moved).is_file().then_some(k.track?)
}

/// Le titre, l'artiste et la pochette, dans le fichier même : il les garde partout où il ira.
fn label(mp3: &Path, w: &What, image: Option<Vec<u8>>, url: &str) -> Res<()> {
    fn bad(_: impl std::fmt::Debug) -> Error {
        "Le titre n'a pas pu s'écrire dans le fichier.".into()
    }
    let mut f = lofty::read_from_path(mp3).map_err(bad)?;
    let mut t = Tag::new(TagType::Id3v2);
    t.set_title(w.title.clone());
    if !w.artist.is_empty() {
        t.set_artist(w.artist.clone());
    }
    if let Some(a) = &w.album {
        t.set_album(a.clone());
    }
    if let Some(y) = w.year {
        t.insert_text(ItemKey::RecordingDate, y.to_string());
    }
    // D'où il vient : Windows le montre dans les propriétés du fichier.
    t.set_comment(url.into());
    if let Some(i) = image {
        t.push_picture(Picture::unchecked(i).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build());
    }
    f.insert_tag(t);
    f.save_to_path(mp3, WriteOptions::default()).map_err(bad)
}

/// Range le fichier sous ce nom, ou sous un nom voisin s'il est pris. Il n'apparaît qu'une fois entier.
fn shelve(from: &Path, dir: &Path, name: &str) -> Res<PathBuf> {
    let bad = |e: std::io::Error| if is_full(&e) { e.into() } else { Error(format!("Platine n'a pas le droit d'écrire dans « {} ».", dir.display())) };
    fs::create_dir_all(dir).map_err(bad)?;
    let to = (1..1000).map(|n| dir.join(if n == 1 { format!("{name}.mp3") } else { format!("{name} ({n}).mp3") })).find(|f| !f.exists()).ok_or("Il y a déjà trop de morceaux de ce nom.")?;
    let part = to.with_extension("mp3.part");
    let r = fs::copy(from, &part).map_err(bad).and_then(|_| fs::rename(&part, &to).map_err(bad));
    if r.is_err() {
        let _ = fs::remove_file(&part);
    }
    r.map(|()| to)
}

/// Attend que le fichier soit entré dans la bibliothèque.
fn track_of(core: &Core, file: &Path, patience: Duration) -> Option<i64> {
    let start = Instant::now();
    let path = file.to_string_lossy();
    loop {
        let id = core.db.lock().query_row("SELECT id FROM tracks WHERE path = ? AND absent = 0 AND refused IS NULL", [&path], |r| r.get(0)).ok();
        if id.is_some() || start.elapsed() > patience {
            return id;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Arrête l'outil, et ceux qu'il a lancés.
fn kill(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill").args(["/PID", &child.id().to_string(), "/T", "/F"]).creation_flags(NO_WINDOW).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    let _ = child.kill();
    let _ = child.wait();
}
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// Lance l'outil et écoute ce qu'il dit, ligne par ligne. Ce qui s'adresse à Platine commence par « PLATINE- », sans accent :
/// ceux-là se perdent parfois en route, sous Windows.
fn run(tools: &tools::Tools, dir: &Path, args: &[&str], stop: &AtomicBool, mut hear: impl FnMut(&str)) -> Result<(), Trouble> {
    let mut c = Command::new(&tools.reader);
    c.args(["--ignore-config", "--no-warnings", "--color", "never", "--encoding", "utf-8", "--socket-timeout", "20", "--retries", "4"]).arg("--cache-dir").arg(dir.join("outils").join("cache"));
    if let Some(d) = &tools.deno {
        c.arg("--js-runtimes").arg(format!("deno:{}", d.display()));
    }
    c.args(args).env("PYTHONUTF8", "1").env("DENO_NO_UPDATE_CHECK", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(NO_WINDOW);
    }
    let mut child = c.spawn().map_err(|_| Trouble::Stale("L'outil qui lit YouTube ne démarre pas. Un antivirus l'a peut-être arrêté.".into()))?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let (tell, lines) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        // Une ligne mal écrite ne doit pas faire taire les suivantes.
        for l in out.into_iter().flat_map(|o| BufReader::new(o).split(b'\n')) {
            let Ok(l) = l else { break };
            if tell.send(String::from_utf8_lossy(&l).trim_end().into()).is_err() {
                break;
            }
        }
    });
    let complaints = std::thread::spawn(move || {
        let mut b = vec![];
        if let Some(e) = err {
            let _ = e.take(100_000).read_to_end(&mut b);
        }
        String::from_utf8_lossy(&b).into_owned()
    });
    let mut last = Instant::now();
    loop {
        match lines.recv_timeout(Duration::from_millis(150)) {
            Ok(l) => {
                last = Instant::now();
                hear(&l);
            }
            Err(mpsc::RecvTimeoutError::Timeout) if last.elapsed() > SILENCE => {
                kill(&mut child);
                return Err(Trouble::Halt("YouTube met trop longtemps à répondre. Réessaie plus tard.".into()));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if stop.load(Relaxed) {
            kill(&mut child);
            return Err(Trouble::Stopped);
        }
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    if ok { Ok(()) } else { Err(explain(&complaints.join().unwrap_or_default())) }
}

/// Ce que l'outil reproche, avec des mots de tous les jours.
fn explain(said: &str) -> Trouble {
    let low = said.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| low.contains(w));
    let say = |s: &str| Trouble::Say(s.into());
    if has(&["not a bot", "http error 429", "too many requests", "rate-limit", "rate limit", "try again later"]) {
        Trouble::Halt("YouTube trouve que ce PC lui demande trop de choses. Réessaie dans une heure ou deux.".into())
    } else if has(&["requested format is not available", "only images are available"]) {
        // La vidéo est bien là : c'est l'outil qui ne sait plus en prendre le son.
        Trouble::Stale("YouTube n'a pas donné le son de cette vidéo. Réessaie plus tard.".into())
    } else if has(&["private video", "video is private"]) {
        say("Cette vidéo est privée.")
    } else if has(&["confirm your age", "age-restricted", "inappropriate for some users"]) {
        say("YouTube réserve cette vidéo aux adultes connectés : Platine ne peut pas la lire.")
    } else if has(&["members-only", "members only", "join this channel"]) {
        say("Cette vidéo est réservée aux membres de la chaîne.")
    } else if has(&["premium members", "requires payment", "requires purchase"]) {
        say("Cette vidéo est payante : Platine ne peut pas la lire.")
    } else if has(&["drm protected", "drm-protected"]) {
        say("Cette vidéo est protégée contre la copie.")
    } else if has(&["premieres in", "live event will begin", "live event has ended", "is upcoming"]) {
        say("Cette vidéo n'est pas encore disponible.")
    } else if has(&["in your country", "geo restrict", "geo-restrict"]) {
        say("Cette vidéo n'est pas disponible dans ton pays.")
    } else if has(&["video unavailable", "is not available", "has been removed", "no longer available", "account associated with this video has been terminated", "does not exist"]) {
        say("Cette vidéo n'est plus disponible.")
    } else if has(&["getaddrinfo", "timed out", "connection", "network is unreachable", "temporary failure in name resolution", "failed to resolve"]) {
        Trouble::Halt("YouTube ne répond pas. Ce PC est-il relié à internet ?".into())
    } else if has(&["no space left", "not enough space"]) {
        Trouble::Halt("Il n'y a plus de place sur ce PC.".into())
    } else {
        let line = said.lines().filter_map(|l| l.trim().strip_prefix("ERROR: ")).next_back().unwrap_or_default();
        let short: String = line.split(';').next().unwrap_or_default().chars().take(140).collect();
        Trouble::Stale(if short.is_empty() { "YouTube n'a pas donné ce son. Réessaie plus tard.".into() } else { format!("YouTube n'a pas donné ce son : {short}") })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why() {
        let why = |s: &str| match explain(s) {
            Trouble::Say(w) => w,
            Trouble::Halt(w) => format!("! {w}"),
            Trouble::Stale(w) => format!("? {w}"),
            Trouble::Stopped => "arrêté".into(),
        };
        for (said, word) in [
            ("ERROR: [youtube] aqz-KE-bpKQ: Private video. Sign in if you've been granted access to this video", "privée"),
            ("ERROR: [youtube] aqz-KE-bpKQ: Sign in to confirm you’re not a bot. Use --cookies", "! YouTube trouve"),
            ("ERROR: [youtube] aqz-KE-bpKQ: Video unavailable. This content isn’t available, try again later. The current session has been rate-limited by YouTube for up to an hour.", "! YouTube trouve"),
            ("ERROR: [youtube] aqz-KE-bpKQ: Requested format is not available. Use --list-formats for a list of available formats", "? YouTube n'a pas donné le son"),
            ("ERROR: [youtube] aqz-KE-bpKQ: This video is only available to Music Premium members", "payante"),
            ("ERROR: [youtube] aqz-KE-bpKQ: Sign in to confirm your age. This video may be inappropriate for some users.", "adultes"),
            ("ERROR: [youtube] aqz-KE-bpKQ: Video unavailable. This video has been removed by the uploader", "plus disponible"),
            ("ERROR: [youtube] aqz-KE-bpKQ: Unable to download API page: <urlopen error [Errno 11001] getaddrinfo failed>", "! YouTube ne répond pas"),
            ("ERROR: [youtube] aqz-KE-bpKQ: The uploader has not made this video available in your country", "pays"),
            ("WARNING: x\nERROR: [youtube] aqz-KE-bpKQ: Unable to extract player response; please report this issue", "? YouTube n'a pas donné ce son : [youtube] aqz-KE-bpKQ: Unable to extract player response"),
            ("", "? YouTube n'a pas donné"),
        ] {
            assert!(why(said).contains(word), "{said} : {}", why(said));
        }
    }

    #[test]
    fn never_replaces_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let (from, dir) = (tmp.path().join("fini.mp3"), tmp.path().join("YouTube"));
        fs::write(&from, b"nouveau").unwrap();
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("A - B.mp3"), b"le sien").unwrap();
        let to = shelve(&from, &dir, "A - B").unwrap();
        assert_eq!((to.file_name().unwrap().to_str(), fs::read(&to).unwrap(), fs::read(dir.join("A - B.mp3")).unwrap()), (Some("A - B (2).mp3"), b"nouveau".to_vec(), b"le sien".to_vec()));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "rien ne traîne");
    }
}
