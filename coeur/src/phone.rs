//! L'iPhone : l'inviter, le reconnaître, l'oublier. Un appareil à la fois, et seulement ceux que l'on a choisis.
use crate::{
    error::Res,
    library, news, now,
    proof::{self, Key},
    server, web, Core, Error,
};
use parking_lot::Mutex;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, UdpSocket},
    sync::Arc,
    time::{Duration, Instant},
};

const LASTS: Duration = Duration::from_secs(10 * 60);
/// Personne ne devine 80 bits, mais autant ne pas laisser essayer.
const TRIES: u32 = 10;

pub struct Device {
    pub name: String,
    pub key: Key,
    added: i64,
    seen: i64,
    /// La version de Platine qu'il fait tourner. Rien : une des premières, qui ne la disaient pas.
    app: Option<String>,
    /// Dernière fois écrite dans la base : inutile de l'user à chaque pochette.
    saved: i64,
}

struct Invitation {
    code: String,
    until: Instant,
    tries: u32,
}

#[derive(Default)]
pub struct Phones {
    pub devices: Mutex<HashMap<String, Device>>,
    invitation: Mutex<Option<Invitation>>,
    server: Mutex<Option<server::Server>>,
    /// Jusqu'à quand un iPhone a de quoi écouter : le PC ne doit pas s'endormir d'ici là.
    busy: Mutex<Option<Instant>>,
}

impl Phones {
    pub fn load(db: &Connection) -> Res<Self> {
        let devices = db
            .prepare("SELECT id, name, key, added, seen, app FROM devices")?
            .query_map([], |r| Ok((r.get(0)?, Device { name: r.get(1)?, key: r.get(2)?, added: r.get(3)?, seen: r.get(4)?, saved: r.get(4)?, app: r.get(5)? })))?
            .collect::<Result<_, _>>()?;
        Ok(Self { devices: Mutex::new(devices), ..Default::default() })
    }
    /// Un iPhone charge souvent un morceau d'un coup, puis ne demande plus rien jusqu'au suivant.
    pub fn hear(&self, duration: f64) {
        let until = Instant::now() + Duration::from_secs_f64(duration.clamp(0.0, 6.0 * 3600.0)) + Duration::from_secs(10 * 60);
        let mut busy = self.busy.lock();
        *busy = (*busy).max(Some(until));
    }
}

/// Ce que l'écran du PC montre.
pub fn status(core: &Core) -> Res<Value> {
    let p = &core.phones;
    let mut invitation = p.invitation.lock();
    if invitation.as_ref().is_some_and(|i| i.until < Instant::now()) {
        *invitation = None;
    }
    let port = p.server.lock().as_ref().map(|s| s.port);
    let places = addresses();
    let invited = match (&*invitation, port) {
        (Some(i), Some(port)) => {
            let link = link(core, &i.code, port, &places)?;
            json!({ "code": proof::spaced(&i.code), "address": format!("{}:{port}", places.first().copied().unwrap_or(Ipv4Addr::LOCALHOST)), "link": link, "qr": qr(&link)?, "seconds": i.until.saturating_duration_since(Instant::now()).as_secs() })
        }
        _ => Value::Null,
    };
    // La dernière à ne pas dire son numéro était la 0.3.0.
    let latest = core.news.phone();
    let old = |d: &Device| latest.as_deref().is_some_and(|l| news::newer(l, d.app.as_deref().unwrap_or("0.3.0")));
    let mut devices: Vec<_> = p.devices.lock().iter().map(|(id, d)| json!({ "id": id, "name": d.name, "added": d.added, "seen": d.seen, "app": d.app, "old": old(d) })).collect();
    devices.sort_by_key(|d| d["added"].as_i64());
    Ok(json!({ "open": port.is_some(), "port": port, "online": !places.is_empty(), "invitation": invited, "devices": devices, "app": latest, "now": now() }))
}

/// Ouvre la porte aux iPhone, et s'en souvient pour les prochains lancements.
pub fn open(core: &Arc<Core>) -> Res<()> {
    let mut server = core.phones.server.lock();
    if server.is_none() {
        let wanted = library::get_note(core, "port")?.and_then(|n| n.0.as_u64()).unwrap_or(server::PORT as u64) as u16;
        let s = server::start(core, wanted)?;
        // Le même port d'une fois sur l'autre : l'iPhone le retient.
        library::set_note(core, "port", &library::Note(json!(s.port)))?;
        *server = Some(s);
    }
    library::set_note(core, "phone", &library::Note(json!(true)))
}

/// Ferme la porte, sans oublier qu'elle était ouverte.
pub fn stop(core: &Core) {
    *core.phones.invitation.lock() = None;
    *core.phones.server.lock() = None;
}

pub fn close(core: &Core) -> Res<()> {
    stop(core);
    library::set_note(core, "phone", &library::Note(json!(false)))
}

/// Au lancement : la porte se rouvre si elle l'était.
pub fn resume(core: &Arc<Core>) -> Res<()> {
    match library::get_note(core, "phone")? {
        Some(library::Note(Value::Bool(true))) => open(core),
        _ => Ok(()),
    }
}

pub fn is_open(core: &Core) -> bool {
    core.phones.server.lock().is_some()
}

pub fn is_listening(core: &Core) -> bool {
    core.phones.busy.lock().is_some_and(|t| t > Instant::now())
}

pub fn invite(core: &Arc<Core>) -> Res<()> {
    open(core)?;
    *core.phones.invitation.lock() = Some(Invitation { code: proof::new_code(), until: Instant::now() + LASTS, tries: 0 });
    Ok(())
}

pub fn cancel(core: &Core) {
    *core.phones.invitation.lock() = None;
}

pub fn forget(core: &Arc<Core>, id: &str) -> Res<()> {
    web::revoke(core, id)?;
    core.phones.devices.lock().remove(id);
    core.db.lock().execute("DELETE FROM devices WHERE id = ?", [id])?;
    Ok(())
}

/// Une adresse que l'appareil photo de l'iPhone ouvre directement dans l'appli.
fn link(core: &Core, code: &str, port: u16, places: &[Ipv4Addr]) -> Res<String> {
    let hosts = places.iter().map(|a| a.to_string()).collect::<Vec<_>>().join(",");
    Ok(format!("platine://relier?h={hosts}&p={port}&c={code}&i={}&n={}", identity(core)?, escape(&computer_name())))
}

/// Ce qui distingue ce PC d'un autre, même s'ils portent le même nom.
pub fn identity(core: &Core) -> Res<String> {
    if let Some(library::Note(Value::String(id))) = library::get_note(core, "pc")? {
        return Ok(id);
    }
    let id = proof::hex(&proof::random::<8>());
    library::set_note(core, "pc", &library::Note(json!(id)))?;
    Ok(id)
}

pub fn computer_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|v| std::env::var(v).ok()).or_else(|| std::fs::read_to_string("/etc/hostname").ok()).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Mon PC".into())
}

fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Un carré par point noir, prêt à dessiner.
fn qr(text: &str) -> Res<Value> {
    let q = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M).map_err(|_| Error("Le QR code ne peut pas être dessiné.".into()))?;
    let (w, dots) = (q.width(), q.to_colors());
    let path: String = dots.iter().enumerate().filter(|(_, c)| **c == qrcode::Color::Dark).map(|(i, _)| format!("M{} {}h1v1h-1z", i % w, i / w)).collect();
    Ok(json!({ "size": w, "path": path }))
}

/// Les adresses de ce PC chez soi, la plus probable d'abord. Les réseaux des machines virtuelles viennent en dernier.
pub fn addresses() -> Vec<Ipv4Addr> {
    // Le chemin que prendrait une demande vers l'extérieur. Rien n'est envoyé.
    let main = UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect("192.0.2.1:9").map(|_| s)).and_then(|s| s.local_addr()).ok().and_then(|a| match a.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    });
    let mut all: Vec<Ipv4Addr> = if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter_map(|i| if let IpAddr::V4(ip) = i.ip() { Some(ip) } else { None }).filter(|ip| ip.is_private()).collect();
    let rank = |ip: &Ipv4Addr| match ip.octets() {
        _ if Some(*ip) == main => 0,
        [192, 168, 56, _] => 4,
        [192, 168, ..] => 1,
        [10, ..] => 2,
        _ => 3,
    };
    all.extend(main.filter(|m| m.is_private()));
    all.sort_by_key(|ip| (rank(ip), *ip));
    all.dedup();
    all.truncate(4);
    all
}

#[derive(Deserialize)]
pub struct Hello {
    id: String,
    name: String,
    time: i64,
    proof: String,
}

#[derive(Serialize)]
pub struct Welcome {
    /// Le nom du PC.
    name: String,
    /// La preuve que c'est bien lui, et pas un autre qui répondrait à sa place.
    proof: String,
}

/// Un iPhone qui a lu le code. Le code ne sert qu'une fois.
pub fn pair(core: &Core, hello: &Hello) -> Res<Welcome> {
    const NO: &str = "Ce code n'est plus valable. Demande un nouveau code sur le PC.";
    let name: String = hello.name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    if hello.id.len() != 36 || !hello.id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') || name.is_empty() {
        return Err(NO.into());
    }
    let mut invitation = core.phones.invitation.lock();
    let Some(i) = invitation.as_mut().filter(|i| i.until > Instant::now()) else { return Err(NO.into()) };
    if !proof::check(i.code.as_bytes(), &["relier", &hello.id, &hello.name, &hello.time.to_string()], &hello.proof) {
        i.tries += 1;
        if i.tries >= TRIES {
            *invitation = None;
        }
        return Err(NO.into());
    }
    let key = proof::device_key(&i.code, &hello.id);
    let welcome = Welcome { name: computer_name(), proof: proof::sign(i.code.as_bytes(), &["pc", &hello.id]) };
    *invitation = None;
    let t = now();
    core.db.lock().execute("INSERT INTO devices (id, name, key, added, seen) VALUES (?1, ?2, ?3, ?4, ?4) ON CONFLICT (id) DO UPDATE SET name = ?2, key = ?3, seen = ?4", params![hello.id, name, key, t])?;
    core.phones.devices.lock().insert(hello.id.clone(), Device { name, key, added: t, seen: t, saved: t, app: None });
    Ok(welcome)
}

/// Cet appareil dit quelle version de Platine il fait tourner.
pub fn runs(core: &Core, id: &str, app: &str) {
    let app: String = app.chars().filter(|c| c.is_ascii_digit() || *c == '.').take(20).collect();
    match core.phones.devices.lock().get_mut(id) {
        Some(d) if d.app.as_ref() != Some(&app) => d.app = Some(app.clone()),
        _ => return,
    }
    let _ = core.db.lock().execute("UPDATE devices SET app = ? WHERE id = ?", params![app, id]);
}

/// Cet appareil vient de se montrer.
pub fn saw(core: &Core, id: &str) {
    let t = now();
    let mut devices = core.phones.devices.lock();
    let Some(d) = devices.get_mut(id) else { return };
    d.seen = t;
    if t - d.saved > 60_000 {
        d.saved = t;
        drop(devices);
        let _ = core.db.lock().execute("UPDATE devices SET seen = ? WHERE id = ?", params![t, id]);
    }
}
