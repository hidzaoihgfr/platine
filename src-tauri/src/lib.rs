//! La fenêtre de Platine. Tout ce qui touche à la musique est dans le cœur ; ici, seulement ce qui parle à Windows.
#[cfg(windows)]
mod system;

use coeur::{Core, Res};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc, time::Duration};
use tauri::{http, AppHandle, Manager, State, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_window_state::StateFlags;

/// La bibliothèque, ou la raison pour laquelle elle ne s'ouvre pas : l'écran la montrera.
struct Library(Res<Arc<Core>>);

fn show(w: &WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

/// Tout ce que l'écran demande passe par ici, sur un fil à part : un disque lent ne fige pas la fenêtre.
#[tauri::command]
async fn core(app: AppHandle, library: State<'_, Library>, name: String, args: Value) -> Result<Value, String> {
    let core = library.0.clone().map_err(|e| e.0)?;
    tauri::async_runtime::spawn_blocking(move || answer(&app, &core, &name, &args)).await.map_err(|_| "Platine n'a pas pu répondre.".to_string())?
}

fn answer(app: &AppHandle, core: &Arc<Core>, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "pick_folder" => {
            let mut ask = app.dialog().file().set_title("Choisis ton dossier de musique");
            if let Some(w) = app.get_webview_window("main") {
                ask = ask.set_parent(&w);
            }
            Ok(json!(ask.blocking_pick_folder().and_then(|f| f.into_path().ok())))
        }
        "music_folder" => Ok(json!(app.path().audio_dir().ok().filter(|d| d.is_dir()))),
        "reveal" => {
            let path = core.path_of(args["id"].as_i64().unwrap_or_default()).map_err(|e| e.0)?;
            tauri_plugin_opener::reveal_item_in_dir(path).map(|()| Value::Null).map_err(|_| "Ce fichier est introuvable. Le disque est-il branché ?".into())
        }
        // Ce que Windows montre et que les touches du clavier commandent. Une panne ici n'arrête pas la musique.
        #[cfg(windows)]
        "now_playing" => {
            if let Some(panel) = app.try_state::<system::Panel>() {
                let now = serde_json::from_value(args["now"].clone()).unwrap_or_default();
                let _ = panel.show(now, |name| core.picture_file(name));
            }
            Ok(Value::Null)
        }
        _ => core.call(name, args).map_err(|e| e.0),
    }
}

/// Les morceaux et les pochettes, sous l'adresse « musique: » que seul l'écran de Platine peut ouvrir.
fn media(app: &AppHandle, request: http::Request<Vec<u8>>, responder: tauri::UriSchemeResponder) {
    let Ok(core) = app.state::<Library>().0.clone() else {
        return responder.respond(http::Response::builder().status(503).body(vec![]).unwrap_or_default());
    };
    tauri::async_runtime::spawn_blocking(move || {
        let range = request.headers().get("range").and_then(|r| r.to_str().ok());
        let r = core.media(request.uri().path(), range);
        let answer = r.headers.into_iter().fold(http::Response::builder().status(r.status), |b, (k, v)| b.header(k, v));
        responder.respond(answer.body(r.body).unwrap_or_default());
    });
}

/// Écrit les erreurs internes dans « erreurs.txt », à côté de la bibliothèque : elles restent sur ce PC.
fn keep_errors(dir: &Path, version: String) {
    use std::io::Write;
    let file = dir.join("erreurs.txt");
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Repart de zéro au-delà de 200 Ko.
        let big = std::fs::metadata(&file).is_ok_and(|m| m.len() > 200_000);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).append(!big).truncate(big).open(&file) {
            let _ = writeln!(f, "{version} | {info}");
        }
        before(info);
    }));
}

pub fn run() {
    let context = tauri::generate_context!();
    #[cfg(windows)]
    system::introduce(&context.config().identifier);
    tauri::Builder::default()
        // Une seule fenêtre : rouvrir Platine montre celle qui est déjà là.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                show(&w);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_window_state::Builder::new().with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED).build())
        .register_asynchronous_uri_scheme_protocol("musique", |ctx, request, responder| media(ctx.app_handle(), request, responder))
        .invoke_handler(tauri::generate_handler![core])
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let _ = std::fs::create_dir_all(&dir);
            keep_errors(&dir, app.package_info().version.to_string());
            app.manage(Library(Core::open(&dir)));
            // La fenêtre ne naît qu'une fois la bibliothèque ouverte : l'écran la demande aussitôt.
            let w = WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0])?.build()?;
            #[cfg(windows)]
            if let Ok(panel) = system::Panel::new(&w) {
                app.manage(panel);
            }
            // L'écran la montre quand il est prêt. S'il n'y arrive pas, elle s'ouvre quand même.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                if !w.is_visible().unwrap_or(true) {
                    show(&w);
                }
            });
            Ok(())
        })
        .run(context)
        .expect("Platine ne peut pas s'ouvrir");
}
