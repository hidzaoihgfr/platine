//! La porte par laquelle l'iPhone écoute la musique de ce PC, sur le réseau de la maison.
//! Tout est signé (voir `proof.rs`), sauf dire bonjour et se relier avec un code.
use crate::{error::Res, media, phone, proof, tags, Core, Error};
use axum::{
    body::{Body, Bytes},
    extract::{rejection::QueryRejection, Path, Query, State},
    http::{header, HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{net::Ipv4Addr, sync::Arc, time::Duration};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;
use tower_http::compression::{predicate::{NotForContentType, Predicate, SizeAbove}, CompressionLayer};

pub const PORT: u16 = 4533;
/// Une adresse de morceau reste bonne une journée : le temps d'une longue écoute, ou d'un téléchargement la nuit.
const LINK_LASTS: i64 = 26 * 3600;
/// Un changement, lui, doit être récent : il ne peut pas être rejoué plus tard.
const ORDER_LASTS: i64 = 10 * 60;

/// Ce qu'un iPhone peut faire. Choisir les dossiers ou autoriser d'autres appareils reste l'affaire du PC.
const ALLOWED: [&str; 9] = ["rescan", "scan_status", "set_favorite", "create_playlist", "rename_playlist", "delete_playlist", "set_playlist", "add_to_playlist", "count_play"];

pub struct Server {
    pub port: u16,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Drop for Server {
    fn drop(&mut self) {
        // Coupe tout, même un morceau en cours d'envoi.
        if let Some(r) = self.runtime.take() {
            r.shutdown_background();
        }
    }
}

pub fn start(core: &Arc<Core>, wanted: u16) -> Res<Server> {
    let take = |port| std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).ok();
    // La même porte que la dernière fois, quitte à attendre un instant que le Platine d'avant finisse de partir.
    // Si un autre programme la tient, les suivantes feront l'affaire : l'iPhone les essaie aussi.
    let again = (0..8).find_map(|i| {
        std::thread::sleep(Duration::from_millis(if i == 0 { 0 } else { 100 }));
        take(wanted)
    });
    let listener = again.or_else(|| (PORT..PORT + 10).find_map(take)).ok_or("Aucun port n'est libre pour l'iPhone sur ce PC.")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("iphone").enable_all().build()?;
    // La musique et les images sont déjà serrées : seule la bibliothèque gagne à l'être.
    let squeeze = CompressionLayer::new().compress_when(SizeAbove::new(512).and(NotForContentType::const_new("audio/")).and(NotForContentType::const_new("image/")));
    let app = Router::new()
        .route("/", get(hello))
        .route("/relier", post(pair))
        .route("/bibliotheque", get(library))
        .route("/commande/{name}", post(command))
        .route("/audio/{file}", get(audio))
        .route("/pochette/{name}", get(picture))
        .route("/web", get(web))
        .layer(squeeze)
        .with_state(core.clone());
    runtime.spawn(async move {
        if let Ok(l) = tokio::net::TcpListener::from_std(listener) {
            let _ = axum::serve(l, app).await;
        }
    });
    Ok(Server { port, runtime: Some(runtime) })
}

type App = State<Arc<Core>>;

/// Une réponse qui n'est pas ce qu'on espérait, avec une phrase à montrer.
struct No(StatusCode, Value);
impl IntoResponse for No {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}
impl From<Error> for No {
    fn from(e: Error) -> Self {
        No(StatusCode::BAD_REQUEST, json!({ "error": e.0 }))
    }
}
fn nothing() -> No {
    No(StatusCode::NOT_FOUND, json!({ "error": "Ce morceau n'est plus sur le PC." }))
}

/// La base et le disque font attendre : à l'écart, pour que les autres demandes passent.
async fn aside<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, No> {
    tokio::task::spawn_blocking(f).await.map_err(|_| No(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": "Platine n'a pas pu répondre." })))
}

#[derive(Deserialize)]
struct Signed {
    /// L'appareil.
    a: String,
    /// L'heure, en secondes.
    t: i64,
    /// La signature.
    s: String,
}

/// Sans signature du tout, la réponse doit rester la nôtre.
type Proof = Result<Query<Signed>, QueryRejection>;

fn seconds() -> i64 {
    crate::now() / 1000
}

fn verify(core: &Core, q: Proof, method: &Method, uri: &Uri, body: &[u8], lasts: i64) -> Result<(), No> {
    let refuse = |why: &str| No(StatusCode::UNAUTHORIZED, json!({ "error": why, "time": seconds() }));
    let Ok(Query(q)) = q else { return Err(refuse("signature")) };
    let key = core.phones.devices.lock().get(&q.a).map(|d| d.key).ok_or_else(|| refuse("inconnu"))?;
    if !proof::check(&key, &[method.as_str(), uri.path(), &q.t.to_string(), &proof::digest(body)], &q.s) {
        return Err(refuse("signature"));
    }
    if seconds().abs_diff(q.t) > lasts as u64 {
        return Err(refuse("heure"));
    }
    phone::saw(core, &q.a);
    Ok(())
}

/// Pour reconnaître ce PC parmi d'autres, et mettre les montres à l'heure.
async fn hello(State(core): App) -> Result<Json<Value>, No> {
    let id = aside(move || phone::identity(&core)).await??;
    Ok(Json(json!({ "platine": id, "name": phone::computer_name(), "time": seconds() })))
}

async fn pair(State(core): App, Json(hello): Json<phone::Hello>) -> Result<Json<phone::Welcome>, No> {
    Ok(Json(aside(move || phone::pair(&core, &hello)).await??))
}

async fn library(State(core): App, q: Proof, method: Method, uri: Uri, headers: HeaderMap) -> Result<Response, No> {
    let device = q.as_ref().map(|q| q.a.clone()).unwrap_or_default();
    verify(&core, q, &method, &uri, b"", ORDER_LASTS)?;
    let app = headers.get("platine").and_then(|h| h.to_str().ok()).map(String::from);
    let text = aside(move || {
        if let Some(app) = app {
            phone::runs(&core, &device, &app);
        }
        // La fenêtre du PC est peut-être fermée : c'est l'iPhone qui donne l'occasion de chercher les nouveautés.
        core.refresh_if_old();
        crate::library::for_phone(&core, None)
    })
    .await??;
    let tag = format!("\"{}\"", &proof::digest(text.as_bytes())[..20]);
    if headers.get(header::IF_NONE_MATCH).and_then(|h| h.to_str().ok()).is_some_and(|h| h.contains(tag.trim_matches('"'))) {
        return Ok((StatusCode::NOT_MODIFIED, [(header::ETAG, tag)]).into_response());
    }
    Ok(([(header::CONTENT_TYPE, "application/json".to_string()), (header::ETAG, tag)], text).into_response())
}

/// De quoi lire la copie en ligne, chiffré pour cet iPhone : le Wi-Fi de la maison n'en voit rien.
async fn web(State(core): App, q: Proof, method: Method, uri: Uri) -> Result<Json<Value>, No> {
    let device = q.as_ref().map(|q| q.a.clone()).unwrap_or_default();
    verify(&core, q, &method, &uri, b"", ORDER_LASTS)?;
    Ok(Json(json!({ "sealed": aside(move || crate::web::pass(&core, &device)).await?? })))
}

async fn command(State(core): App, Path(name): Path<String>, q: Proof, method: Method, uri: Uri, body: Bytes) -> Result<Json<Value>, No> {
    verify(&core, q, &method, &uri, &body, ORDER_LASTS)?;
    if !ALLOWED.contains(&name.as_str()) {
        return Err(No(StatusCode::FORBIDDEN, json!({ "error": "Cela se fait sur le PC." })));
    }
    let args: Value = serde_json::from_slice(&body).map_err(Error::from)?;
    let answer = aside(move || {
        let r = core.call(&name, &args);
        // L'écran du PC, s'il est ouvert, doit le montrer aussi.
        if !["rescan", "scan_status"].contains(&name.as_str()) {
            core.scan.changed();
        }
        r
    })
    .await??;
    Ok(Json(json!({ "ok": answer })))
}

async fn picture(State(core): App, Path(name): Path<String>, q: Proof, method: Method, uri: Uri) -> Result<Response, No> {
    verify(&core, q, &method, &uri, b"", LINK_LASTS)?;
    let body = aside(move || core.pictures.find(&name)).await?.ok_or_else(nothing)?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], body).into_response())
}

/// « 12.mp3 » : le numéro suffit, l'extension aide l'iPhone à reconnaître le format.
async fn audio(State(core): App, Path(file): Path<String>, q: Proof, method: Method, uri: Uri, headers: HeaderMap) -> Result<Response, No> {
    verify(&core, q, &method, &uri, b"", LINK_LASTS)?;
    let id: i64 = file.split('.').next().and_then(|n| n.parse().ok()).ok_or_else(nothing)?;
    let path = aside(move || {
        core.phones.hear(core.duration_of(id));
        core.path_of(id)
    })
    .await?
    .map_err(|_| nothing())?;
    let kind = tags::PLAYED.iter().find(|(e, _)| *e == tags::extension(&path)).map_or("application/octet-stream", |(_, k)| k);
    let mut f = tokio::fs::File::open(&path).await.map_err(|_| nothing())?;
    let size = f.metadata().await.map_err(|_| nothing())?.len();
    let common = [(header::CONTENT_TYPE, kind.to_string()), (header::ACCEPT_RANGES, "bytes".into())];
    let (status, from, to) = match headers.get(header::RANGE).and_then(|r| r.to_str().ok()) {
        None => (StatusCode::OK, 0, size.saturating_sub(1)),
        Some(r) => match media::bounds(r, size) {
            Some((from, to)) => (StatusCode::PARTIAL_CONTENT, from, to),
            None => return Ok((StatusCode::RANGE_NOT_SATISFIABLE, common, [(header::CONTENT_RANGE, format!("bytes */{size}"))]).into_response()),
        },
    };
    f.seek(std::io::SeekFrom::Start(from)).await.map_err(|_| nothing())?;
    let length = if size == 0 { 0 } else { to - from + 1 };
    let body = Body::from_stream(ReaderStream::with_capacity(f.take(length), 64 * 1024));
    let mut r = (status, common, [(header::CONTENT_LENGTH, length.to_string())], body).into_response();
    if status == StatusCode::PARTIAL_CONTENT {
        r.headers_mut().insert(header::CONTENT_RANGE, format!("bytes {from}-{to}/{size}").parse().expect("des chiffres"));
    }
    Ok(r)
}
