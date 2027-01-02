//! Installer la version suivante sans déranger. Le cœur l'a téléchargée et vérifiée ; son installateur remplace Platine, puis le relance.
//! Tout seul, cela n'arrive que si personne ne regarde ni n'écoute : fenêtre fermée depuis un moment, ou Platine que l'on quitte.
use crate::startup;
use coeur::Core;
use serde_json::json;
use std::{
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

/// Une page de versions pour les essais, sur ce PC même. Nulle part ailleurs.
pub fn page() -> Option<String> {
    std::env::var("PLATINE_VERSIONS").ok().filter(|p| p.starts_with("http://127.0.0.1:"))
}

/// L'installateur est lancé : la fermeture de Platine n'a plus à s'en occuper.
static STARTED: AtomicBool = AtomicBool::new(false);

pub enum How {
    /// Devant la personne, qui l'a demandé : une petite barre, puis la fenêtre revient.
    Shown,
    /// Platine était près de l'heure, sans fenêtre : il y revient.
    Hidden,
    /// La personne le quitte : il sera neuf la prochaine fois.
    Leaving,
}

/// Vrai si l'installateur est parti. Platine doit alors se fermer.
pub fn install(core: &Arc<Core>, how: How) -> bool {
    let asked = matches!(how, How::Shown);
    let Some((version, file)) = core.next_version(!asked) else { return false };
    // Deux essais pour rien : quelque chose l'empêche, un antivirus par exemple. On n'insiste plus, sauf si la personne le demande.
    let tried = core.call("get_note", &json!({ "key": "update_tried" })).unwrap_or_default();
    let times = if tried["version"] == version.as_str() { tried["times"].as_u64().unwrap_or(0) } else { 0 };
    if !asked && times >= 2 {
        return false;
    }
    let _ = core.call("set_note", &json!({ "key": "update_tried", "value": { "version": version, "times": times + 1 } }));
    let args: &[&str] = match how {
        How::Shown => &["/P", "/R", "/UPDATE"],
        How::Hidden => &["/S", "/R", "/UPDATE", "/ARGS", startup::FLAG],
        How::Leaving => &["/S", "/UPDATE"],
    };
    let started = Command::new(file).args(args).spawn().is_ok();
    STARTED.store(started, Relaxed);
    started
}

/// Attend le bon moment.
pub fn watch(app: AppHandle, core: Arc<Core>) {
    let calm = Duration::from_secs(if page().is_some() { 6 } else { 3 * 60 });
    std::thread::spawn(move || {
        let mut since = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            if app.get_webview_window("main").is_some() || core.plays_for_phones() || core.is_adding() {
                since = Instant::now();
            } else if since.elapsed() > calm {
                if install(&core, How::Hidden) {
                    app.exit(0);
                    return;
                }
                since = Instant::now();
            }
        }
    });
}

/// Platine se ferme. Si c'est Windows qui s'éteint, ce n'est pas le moment : il couperait l'installation au milieu.
pub fn leaving(core: &Arc<Core>) {
    if !STARTED.load(Relaxed) && unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } == 0 {
        install(core, How::Leaving);
    }
}
