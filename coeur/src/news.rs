//! Les nouvelles versions de Platine, publiées sur la page du projet. Le PC prend la sienne tout seul. L'iPhone ne peut qu'être prévenu :
//! Apple n'y laisse entrer une appli que signée au nom de la personne, depuis un ordinateur.
use crate::{
    error::Res,
    github::{self, Missed, Piece},
    library, Core, Error,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

/// La page du projet, désigné par son numéro : il reste le même si le projet ou son compte change de nom,
/// et personne d'autre ne pourra jamais le prendre.
const PAGE: &str = "https://api.github.com/repositories/1520185811/releases/latest";
/// Un fichier qui viendrait d'ailleurs est refusé.
const FILES: &str = "https://github.com/";
const SETUP: &str = "Platine-setup.exe";
const PHONE: &str = "Platine.ipa";
const OFTEN: Duration = Duration::from_secs(6 * 3600);
/// Sans internet, ou si la page ne répond pas. Un fichier refusé attend comme les autres fois : il ne doit pas revenir trois fois par heure.
const SOONER: Duration = Duration::from_secs(20 * 60);
/// Le temps que Platine s'ouvre, et que la musique commence.
const SETTLE: Duration = Duration::from_secs(20);
const AWAY: &str = "La page de Platine ne répond pas. Ce PC est-il relié à internet ?";
pub const BUSY: &str = "GitHub reçoit trop de demandes depuis ta connexion. Réessaie dans une heure.";

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Release {
    version: String,
    notes: Vec<String>,
    setup: Option<Piece>,
    phone: Option<Piece>,
}

#[derive(Default)]
struct State {
    last: Option<Release>,
    /// L'installateur de la version suivante, arrivé et vérifié.
    file: Option<PathBuf>,
    looking: bool,
    /// Quand la page a répondu, en millisecondes.
    at: Option<i64>,
    error: Option<String>,
    next: Option<Instant>,
}

#[derive(Default)]
pub struct News {
    state: Mutex<State>,
    /// La version de ce Platine-ci, et le dossier où attend la suivante.
    here: OnceLock<(String, PathBuf)>,
    /// Pour les essais : une autre page que la vraie.
    page: OnceLock<String>,
    /// Un seul regard à la fois.
    one: Mutex<()>,
}

/// « 0.10.0 » vient après « 0.9.3 ». Un numéro que l'on ne comprend pas n'est jamais plus récent.
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| v.split('.').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<_>>>().filter(|p| p.len() == 3);
    matches!((parts(a), parts(b)), (Some(a), Some(b)) if a > b)
}

/// Ce que dit la page : le numéro, les nouveautés, et les deux fichiers.
fn read(v: &Value, files: &str) -> Option<Release> {
    let notes = v["body"].as_str().unwrap_or_default().lines().filter_map(|l| l.trim().strip_prefix("- ")).map(Into::into).collect();
    Some(Release { version: v["tag_name"].as_str()?.trim_start_matches('v').into(), notes, setup: github::piece(v, SETUP, files), phone: github::piece(v, PHONE, files) })
}

/// Une phrase à montrer.
fn phrase(m: Missed) -> Error {
    Error(match m {
        Missed::Away | Missed::Stopped => AWAY.into(),
        Missed::Busy => BUSY.into(),
        Missed::Spoiled => "La nouvelle version est arrivée abîmée. Platine réessaiera.".into(),
        Missed::Disk => "Il n'y a pas assez de place sur ce PC pour la nouvelle version.".into(),
        Missed::Barred => "Ce PC n'a pas laissé entrer la nouvelle version. Un antivirus l'a peut-être arrêtée.".into(),
    })
}

impl News {
    fn mine(&self) -> &str {
        self.here.get().map_or("0.0.0", |h| &h.0)
    }
    /// La version de l'appli iPhone que l'on peut installer en ce moment.
    pub fn phone(&self) -> Option<String> {
        self.state.lock().last.as_ref().filter(|r| r.phone.is_some()).map(|r| r.version.clone())
    }
}

pub fn is_auto(core: &Core) -> bool {
    !matches!(library::get_note(core, "updates"), Ok(Some(library::Note(Value::Bool(false)))))
}

/// Ce que l'écran montre.
pub fn status(core: &Core) -> Value {
    let auto = is_auto(core);
    let (s, mine) = (core.news.state.lock(), core.news.mine());
    let next = s.last.as_ref().filter(|r| newer(&r.version, mine));
    let notes = s.last.as_ref().filter(|r| r.version == mine || next.is_some()).map(|r| &r.notes);
    json!({ "mine": mine, "auto": auto, "next": next.map(|r| &r.version), "notes": notes, "ready": s.file.is_some(), "looking": s.looking, "at": s.at, "error": s.error })
}

/// Va voir la page du projet. S'il y a plus récent, l'installateur arrive aussitôt.
pub fn look(core: &Core) -> Res<()> {
    let n = &core.news;
    let _one = n.one.lock();
    n.state.lock().looking = true;
    let r = look_now(core);
    let mut s = n.state.lock();
    s.looking = false;
    s.next = Some(Instant::now() + if r.as_ref().is_err_and(|e| e.0 == AWAY || e.0 == BUSY) { SOONER } else { OFTEN });
    s.error = r.as_ref().err().map(|e| e.0.clone());
    r
}

fn look_now(core: &Core) -> Res<()> {
    let n = &core.news;
    let (mine, dir) = n.here.get().ok_or("Platine ne connaît pas son propre numéro.")?;
    let page = n.page.get().map_or(PAGE, String::as_str);
    let answer = github::latest(page).map_err(phrase)?;
    // Dans les essais, les fichiers viennent du même endroit que la page.
    let files = n.page.get().map_or(FILES.to_string(), |p| p.split_inclusive('/').take(3).collect());
    let last = read(&answer, &files).ok_or("La page de Platine a répondu quelque chose d'inattendu.")?;
    {
        let mut s = n.state.lock();
        s.at = Some(crate::now());
        s.last = Some(last.clone());
    }
    library::set_note(core, "news", &library::Note(serde_json::to_value(&last)?))?;
    let Some(setup) = last.setup.filter(|_| newer(&last.version, mine)) else {
        // À jour : ce qui attendait ne sert plus.
        n.state.lock().file = None;
        let _ = fs::remove_dir_all(dir);
        return Ok(());
    };
    let to = setup_file(dir, &last.version);
    github::fetch(&setup, &to, &mut |_| true).map_err(phrase)?;
    // Une version passée à côté de laquelle on est passé ne sert plus non plus.
    for f in fs::read_dir(dir)?.flatten().map(|e| e.path()).filter(|f| *f != to) {
        let _ = fs::remove_file(f);
    }
    n.state.lock().file = Some(to);
    Ok(())
}

fn setup_file(dir: &Path, version: &str) -> PathBuf {
    dir.join(format!("Platine-{version}-setup.exe"))
}

/// Se tient au courant, sans se presser.
pub fn follow(core: &Arc<Core>, mine: &str, dir: &Path, page: Option<String>) {
    let testing = page.is_some();
    if let Some(p) = page {
        let _ = core.news.page.set(p);
    }
    let dir = dir.join("mise-a-jour");
    if core.news.here.set((mine.into(), dir.clone())).is_err() {
        return;
    }
    // Ce que la page avait dit la dernière fois, sans attendre qu'elle réponde.
    if let Some(last) = library::get_note(core, "news").ok().flatten().and_then(|n| serde_json::from_value::<Release>(n.0).ok()) {
        let file = Some(setup_file(&dir, &last.version)).filter(|f| newer(&last.version, mine) && last.setup.as_ref().is_some_and(|p| github::is_good(f, p)));
        let mut s = core.news.state.lock();
        (s.last, s.file) = (Some(last), file);
    }
    let weak = Arc::downgrade(core);
    let _ = std::thread::Builder::new().name("nouvelles".into()).spawn(move || {
        if !testing {
            std::thread::sleep(SETTLE);
        }
        while let Some(core) = weak.upgrade() {
            let due = core.news.state.lock().next.is_none_or(|t| Instant::now() >= t);
            if due && is_auto(&core) {
                let _ = look(&core);
            }
            drop(core);
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

/// L'installateur de la version suivante, et son numéro. Vérifié une dernière fois : il va remplacer Platine.
pub fn ready(core: &Core) -> Option<(String, PathBuf)> {
    let (file, last) = {
        let s = core.news.state.lock();
        (s.file.clone()?, s.last.clone()?)
    };
    last.setup.filter(|p| github::is_good(&file, p)).map(|_| (last.version, file))
}

/// Range l'appli de l'iPhone dans ce dossier, prête à y être installée. Un fichier du même nom n'est remplacé que s'il est différent.
pub fn phone_app(core: &Core, dir: &Path) -> Res<PathBuf> {
    let seen = look(core);
    if core.news.phone().is_none() {
        seen?;
    }
    let last = core.news.state.lock().last.clone();
    let (version, piece) = last.and_then(|r| Some((r.version, r.phone?))).ok_or(Error("La page de Platine n'a pas encore l'appli de l'iPhone. Réessaie plus tard.".into()))?;
    let to = dir.join(format!("Platine-{version}.ipa"));
    github::fetch(&piece, &to, &mut |_| true).map_err(phrase)?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        for (a, b, later) in [("0.4.0", "0.3.0", true), ("0.10.0", "0.9.3", true), ("1.0.0", "0.99.99", true), ("0.3.0", "0.3.0", false), ("0.2.9", "0.3.0", false), ("0.4", "0.3.0", false), ("0.4.0-essai", "0.3.0", false), ("", "0.3.0", false)] {
            assert_eq!(newer(a, b), later, "{a} et {b}");
        }
    }

    #[test]
    fn what_the_page_says() {
        let d = "ab".repeat(32);
        let asset = |name: &str, from: &str| json!({ "name": name, "size": 12, "digest": format!("sha256:{d}"), "browser_download_url": format!("{from}v0.4.0/{name}") });
        let page = |assets: Value| json!({ "tag_name": "v0.4.0", "body": "Bonjour\r\n- Une chose\r\n- Une autre : la suite\n", "assets": assets });
        let r = read(&page(json!([asset(SETUP, FILES), asset(PHONE, FILES)])), FILES).unwrap();
        assert_eq!((r.version.as_str(), r.notes), ("0.4.0", vec!["Une chose".to_string(), "Une autre : la suite".into()]));
        assert_eq!((r.setup.unwrap().digest, r.phone.unwrap().size), (d.clone(), 12));
        // Venu d'ailleurs, ou sans empreinte : comme s'il n'y était pas.
        let r = read(&page(json!([asset(SETUP, "https://exemple.fr/hidzaoihgfr/platine/releases/download/"), { "name": PHONE, "size": 1, "digest": null, "browser_download_url": format!("{FILES}x") }])), FILES).unwrap();
        assert_eq!((r.setup, r.phone), (None, None));
        assert_eq!(read(&json!({ "message": "Not Found" }), FILES), None);
    }
}
