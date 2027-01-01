//! Rester là quand la fenêtre est fermée, tant que des iPhone peuvent écouter ou qu'une copie en ligne est à tenir : une icône près de l'heure.
use crate::window;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle,
};

const ID: &str = "platine";

/// L'icône est là quand il le faut, et seulement alors.
pub fn sync(app: &AppHandle, wanted: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        match handle.tray_by_id(ID) {
            None if wanted => drop(build(&handle)),
            Some(_) if !wanted => drop(handle.remove_tray_by_id(ID)),
            _ => {}
        }
    });
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Ouvrir Platine", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id(ID)
        .tooltip("Platine reste là pour ton iPhone")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => window::open(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                window::open(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app).map(drop)
}
