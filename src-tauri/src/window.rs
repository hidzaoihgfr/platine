//! La fenêtre. Fermée pendant que des iPhone peuvent écouter, elle libère sa mémoire, et renaît quand on la redemande.
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};

fn show(w: &WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

/// Montre la fenêtre, ou en ouvre une.
pub fn open(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        return show(&w);
    }
    // À part : Windows se bloquerait si elle naissait au milieu d'un clic.
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = create(&app) {
            // Deux clics de suite : elle existe déjà.
            match app.get_webview_window("main") {
                Some(w) => show(&w),
                None => eprintln!("la fenêtre ne s'ouvre pas : {e}"),
            }
        }
    });
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let w = WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?.build()?;
    #[cfg(windows)]
    {
        let (app, w) = (app.clone(), w.clone());
        let _ = app.clone().run_on_main_thread(move || {
            *app.state::<crate::system::Slot>().0.lock().unwrap_or_else(|e| e.into_inner()) = crate::system::Panel::new(&w).ok();
        });
    }
    // L'écran la montre quand il est prêt. S'il n'y arrive pas, elle s'ouvre quand même.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        if !w.is_visible().unwrap_or(true) {
            show(&w);
        }
    });
    Ok(())
}
