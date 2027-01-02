//! La fenêtre de Platine. Tout ce qui touche à la musique est dans le cœur ; ici, seulement ce qui parle à Windows.
#[cfg(windows)]
mod firewall;
#[cfg(windows)]
mod startup;
#[cfg(windows)]
mod system;
mod tray;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod vault;
mod window;

use coeur::{Core, Res};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};
use tauri::{http, AppHandle, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

/// La bibliothèque, ou la raison pour laquelle elle ne s'ouvre pas : l'écran la montrera.
struct Library(Res<Arc<Core>>);

const KEPT: StateFlags = StateFlags::SIZE.union(StateFlags::POSITION).union(StateFlags::MAXIMIZED);

fn stays(app: &AppHandle) -> bool {
    app.state::<Library>().0.as_ref().is_ok_and(|c| c.stays())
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
            if let Some(panel) = &*app.state::<system::Slot>().0.lock().unwrap_or_else(|e| e.into_inner()) {
                let now = serde_json::from_value(args["now"].clone()).unwrap_or_default();
                let _ = panel.show(now, |name| core.picture_file(name));
            }
            Ok(Value::Null)
        }
        // Ce que seul Windows sait : s'il lance Platine, et s'il laisse entrer l'iPhone.
        #[cfg(windows)]
        "phone" => {
            let mut s = core.call(name, args).map_err(|e| e.0)?;
            s["startup"] = json!(startup::is_on());
            s["allowed"] = json!(s["open"] == false || firewall::is_open());
            Ok(s)
        }
        #[cfg(windows)]
        "phone_allow" => firewall::allow().map(|()| Value::Null),
        #[cfg(windows)]
        "set_startup" => startup::set(args["on"] == true).map(|()| Value::Null).map_err(|_| "Windows refuse de changer ce réglage.".into()),
        // La personne ne veut pas attendre : Platine se ferme, et revient neuf.
        #[cfg(windows)]
        "update_install" => {
            if !update::install(core, update::How::Shown) {
                return Err("La nouvelle version n'est pas encore prête. Réessaie dans un instant.".into());
            }
            app.exit(0);
            Ok(Value::Null)
        }
        // L'appli de l'iPhone : rangée dans les téléchargements, puis montrée, à glisser dans l'outil qui la signe.
        "phone_app" => {
            let dir = app.path().download_dir().map_err(|_| "Le dossier des téléchargements est introuvable.")?;
            let file = core.phone_app(&dir).map_err(|e| e.0)?;
            let _ = tauri_plugin_opener::reveal_item_in_dir(&file);
            Ok(json!(file))
        }
        // Comment installer l'appli sur l'iPhone : la marche à suivre est sur la page du projet.
        "phone_help" => tauri_plugin_opener::open_url("https://github.com/hidzaoihgfr/platine#sur-liphone", None::<&str>).map(|()| Value::Null).map_err(|_| "Le navigateur ne s'ouvre pas.".into()),
        // Les pages de l'hébergeur, dans le navigateur de la personne.
        "web_open" => {
            let page = if args["what"] == "keys" { "https://secure.backblaze.com/app_keys.htm" } else { "https://www.backblaze.com/sign-up/cloud-storage" };
            tauri_plugin_opener::open_url(page, None::<&str>).map(|()| Value::Null).map_err(|_| "Le navigateur ne s'ouvre pas.".into())
        }
        "phone_open" | "phone_close" | "phone_invite" | "web_link" | "web_pause" | "web_forget" => {
            let r = core.call(name, args).map_err(|e| e.0);
            tray::sync(app, core.stays());
            r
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

/// Un iPhone qui écoute n'est pas « quelqu'un devant le PC » : sans cela, Windows s'endormirait au milieu d'un morceau.
/// La musique qui part en ligne, ou qui arrive d'un lien, non plus.
#[cfg(windows)]
fn stay_awake(core: Arc<Core>) {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_SYSTEM_REQUIRED};
    std::thread::spawn(move || loop {
        if core.plays_for_phones() || core.is_sending() || core.is_adding() {
            unsafe { SetThreadExecutionState(ES_SYSTEM_REQUIRED) };
        }
        std::thread::sleep(std::time::Duration::from_secs(30));
    });
}

pub fn run() {
    #[cfg(windows)]
    if std::env::args().any(|a| a == firewall::FLAG) {
        std::process::exit(firewall::write_rule());
    }
    #[cfg(windows)]
    let quiet = |args: &[String]| args.iter().any(|a| a == startup::FLAG);
    #[cfg(not(windows))]
    let quiet = |_: &[String]| false;
    let context = tauri::generate_context!();
    #[cfg(windows)]
    system::introduce(&context.config().identifier);
    tauri::Builder::default()
        // Une seule fenêtre : rouvrir Platine montre celle qui est déjà là.
        .plugin(tauri_plugin_single_instance::init(move |app, args, _| {
            if !quiet(&args) {
                window::open(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_window_state::Builder::new().with_state_flags(KEPT).build())
        .register_asynchronous_uri_scheme_protocol("musique", |ctx, request, responder| media(ctx.app_handle(), request, responder))
        .invoke_handler(tauri::generate_handler![core])
        .on_window_event(|w, e| {
            if let WindowEvent::Destroyed = e {
                // Platine reste peut-être ouvert pour l'iPhone : rien ne doit attendre la fin pour s'enregistrer.
                let _ = w.app_handle().save_window_state(KEPT);
                #[cfg(windows)]
                drop(w.state::<system::Slot>().0.lock().unwrap_or_else(|e| e.into_inner()).take());
            }
        })
        .setup(move |app| {
            let dir = app.path().app_data_dir()?;
            let _ = std::fs::create_dir_all(&dir);
            keep_errors(&dir, app.package_info().version.to_string());
            #[cfg(windows)]
            app.manage(system::Slot::default());
            #[cfg(windows)]
            let (library, brake): (_, coeur::Brake) = (Core::open_with(&dir, Box::new(vault::Windows)), Box::new(system::brake));
            #[cfg(not(windows))]
            let (library, brake): (_, coeur::Brake) = (Core::open(&dir), Box::new(|| None));
            if let Ok(core) = &library {
                // Les essais ont un faux hébergeur et un faux YouTube, sur ce PC même. Nulle part ailleurs.
                let here = |name| std::env::var(name).ok().filter(|h: &String| h.starts_with("http://127.0.0.1:"));
                if let Some(host) = here("PLATINE_HEBERGEUR") {
                    core.use_host(&host, 9_800_000_000);
                }
                if let Some(site) = here("PLATINE_LIENS") {
                    core.use_link_site(None, &site);
                }
                let _ = core.resume_phones();
                core.resume_web(brake);
                #[cfg(windows)]
                let page = update::page();
                #[cfg(not(windows))]
                let page = None;
                core.follow_news(&app.package_info().version.to_string(), &dir, page);
                #[cfg(windows)]
                {
                    stay_awake(core.clone());
                    update::watch(app.handle().clone(), core.clone());
                }
            }
            app.manage(Library(library));
            let stays = stays(app.handle());
            tray::sync(app.handle(), stays);
            if quiet(&std::env::args().collect::<Vec<_>>()) {
                // Lancé par Windows : pas de fenêtre. Et rien à faire ici s'il n'y a ni iPhone à servir, ni copie en ligne à tenir.
                if !stays {
                    std::process::exit(0);
                }
                return Ok(());
            }
            // La fenêtre ne naît qu'une fois la bibliothèque ouverte : l'écran la demande aussitôt.
            Ok(window::create(app.handle())?)
        })
        .build(context)
        .expect("Platine ne peut pas s'ouvrir")
        .run(|app, event| {
            // La dernière fenêtre se ferme, mais l'iPhone écoute encore peut-être, ou de la musique part en ligne.
            if let RunEvent::ExitRequested { code: None, api, .. } = &event {
                if stays(app) {
                    api.prevent_exit();
                }
            }
            #[cfg(windows)]
            if let (RunEvent::Exit, Ok(core)) = (&event, &app.state::<Library>().0) {
                update::leaving(core);
            }
        });
}
