//! Le banc d'essai : le vrai cœur et le vrai écran, mais dans un navigateur ordinaire, que les essais pilotent.
//! Il ne fait pas partie de l'application.
//! Usage : banc <port> <dossier des données> <dossier de l'écran> [dossier proposé par « Choisir un dossier »]
//! Avec HEBERGEUR=<adresse>, la musique en ligne va chez ce faux hébergeur (voir `hebergeur.rs`).
//! Avec NOUVELLES=<adresse>, les nouvelles versions viennent de cette page.
//! Avec LECTEUR=<programme>, les liens YouTube passent par lui (voir `faux_lecteur.rs`).
use coeur::Core;
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
};
use tiny_http::{Header, Method, Request, Response, Server};

static STARTUP: AtomicBool = AtomicBool::new(false);
static ALLOWED: AtomicBool = AtomicBool::new(false);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [port, data, screen, ..] = args.as_slice() else { panic!("usage : banc <port> <données> <écran> [dossier]") };
    let (screen, pick) = (Arc::new(screen.clone()), Arc::new(args.get(3).cloned()));
    let core = Core::open(Path::new(data)).unwrap();
    if let Ok(host) = std::env::var("HEBERGEUR") {
        core.use_host(&host, 9_800_000_000);
    }
    core.resume_phones().unwrap();
    core.resume_web(Box::new(|| None));
    if let Ok(page) = std::env::var("NOUVELLES") {
        let mine: Value = serde_json::from_str(include_str!("../../package.json")).unwrap();
        core.follow_news(mine["version"].as_str().unwrap(), Path::new(data), Some(page));
    }
    if let Ok(tool) = std::env::var("LECTEUR") {
        core.use_link_site(Some(Path::new(&tool)), "http://x/watch?v=");
    }
    let home = Arc::new(Path::new(data).to_path_buf());
    // Les mêmes interdits que dans l'application, à ceci près que la musique arrive ici par la même adresse.
    let conf: Value = serde_json::from_str(&fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src-tauri/tauri.conf.json")).unwrap_or_default()).unwrap_or_default();
    let policy = Arc::new(conf["app"]["security"]["csp"].as_str().unwrap_or("default-src 'self'").replace("musique:", "'self'"));
    let server = Arc::new(Server::http(format!("127.0.0.1:{port}")).unwrap());
    println!("prêt");
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let (server, core, screen, pick, policy, home) = (server.clone(), core.clone(), screen.clone(), pick.clone(), policy.clone(), home.clone());
            std::thread::spawn(move || {
                while let Ok(r) = server.recv() {
                    answer(r, &core, &screen, pick.as_deref(), &policy, &home);
                }
            })
        })
        .collect();
    workers.into_iter().for_each(|w| w.join().unwrap());
}

fn answer(mut r: Request, core: &Arc<Core>, screen: &str, pick: Option<&str>, policy: &str, home: &Path) {
    let url = r.url().split('?').next().unwrap().to_string();
    let head = |k: &str, v: &str| Header::from_bytes(k, v).unwrap();
    if let (Some(name), Method::Post) = (url.strip_prefix("/commande/"), r.method()) {
        let mut text = String::new();
        r.as_reader().read_to_string(&mut text).unwrap();
        let args: Value = serde_json::from_str(&text).unwrap_or_default();
        let result = match name {
            "pick_folder" | "music_folder" => Ok(json!(pick)),
            // Ce que seul Windows sait, imité : il refuse l'iPhone tant qu'on ne l'a pas autorisé.
            "phone" => core.call(name, &args).map(|mut s| {
                s["startup"] = json!(STARTUP.load(Relaxed));
                s["allowed"] = json!(s["open"] == false || ALLOWED.load(Relaxed));
                s
            }),
            "set_startup" => Ok(json!(STARTUP.store(args["on"] == true, Relaxed))),
            "phone_allow" => Ok(json!(ALLOWED.store(true, Relaxed))),
            "phone_help" | "web_open" => Ok(Value::Null),
            // Ici, rien ne s'installe : l'essai vérifie seulement que la demande arrive, avec un fichier prêt.
            "update_install" => core.next_version(false).map(|_| Value::Null).ok_or_else(|| coeur::Error("rien à installer".into())),
            "phone_app" => core.phone_app(home).map(|f| json!(f)),
            _ => core.call(name, &args),
        };
        let body = match result {
            Ok(v) => json!({ "ok": v }),
            Err(e) => json!({ "error": e.0 }),
        };
        let _ = r.respond(Response::from_string(body.to_string()).with_header(head("Content-Type", "application/json")));
        return;
    }
    if let Some(path) = url.strip_prefix("/musique") {
        let range = r.headers().iter().find(|h| h.field.equiv("Range")).map(|h| h.value.to_string());
        let m = core.media(path, range.as_deref());
        let mut answer = Response::from_data(m.body).with_status_code(m.status).with_chunked_threshold(usize::MAX);
        for (k, v) in m.headers {
            answer.add_header(head(k, &v));
        }
        let _ = r.respond(answer);
        return;
    }
    let file = Path::new(screen).join(if url == "/" { "index.html" } else { url.trim_start_matches('/') });
    let kind = match file.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    };
    if url == "/favicon.ico" {
        // Les navigateurs la demandent d'eux-mêmes ; l'application, elle, a sa propre icône.
        let _ = r.respond(Response::empty(204));
        return;
    }
    let _ = match fs::read(&file) {
        Ok(b) => r.respond(Response::from_data(b).with_header(head("Content-Type", kind)).with_header(head("Content-Security-Policy", policy))),
        Err(_) => r.respond(Response::empty(404)),
    };
}
