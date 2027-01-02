//! Le cœur de Platine, sans fenêtre : la bibliothèque, les fichiers et l'envoi des morceaux.
//! L'application Windows s'en sert, les essais aussi, et l'iPhone à travers le réseau de la maison.
mod db;
mod error;
mod github;
mod library;
mod link;
mod media;
mod names;
mod news;
mod osu;
mod phone;
mod pictures;
mod proof;
mod scan;
mod server;
mod tags;
mod web;

pub use error::{Error, Res};
pub use media::Reply;
pub use web::Brake;

use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Core {
    db: Mutex<rusqlite::Connection>,
    pictures: pictures::Pictures,
    scan: scan::Scan,
    phones: phone::Phones,
    web: web::Web,
    news: news::News,
    links: link::Links,
    vault: Box<dyn Vault>,
}

/// Protège un secret avant qu'il soit écrit sur le disque. L'application prête le coffre de Windows.
pub trait Vault: Send + Sync {
    fn seal(&self, secret: &[u8]) -> Option<Vec<u8>>;
    fn unseal(&self, sealed: &[u8]) -> Option<Vec<u8>>;
}
/// Sans coffre : seulement pour les essais.
struct Open;
impl Vault for Open {
    fn seal(&self, secret: &[u8]) -> Option<Vec<u8>> {
        Some(secret.into())
    }
    fn unseal(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        Some(sealed.into())
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Res<T> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null)).map_err(|_| Error(format!("Demande incomplète : il manque « {name} ».")))
}

impl Core {
    /// Ouvre la bibliothèque rangée dans ce dossier, ou en commence une.
    pub fn open(dir: &Path) -> Res<Arc<Self>> {
        Self::open_with(dir, Box::new(Open))
    }

    pub fn open_with(dir: &Path, vault: Box<dyn Vault>) -> Res<Arc<Self>> {
        std::fs::create_dir_all(dir)?;
        let file = dir.join("bibliotheque.db");
        let db = db::open(&file)?;
        std::thread::spawn(move || drop(db::keep_copy(&file)));
        let phones = phone::Phones::load(&db)?;
        let core = Arc::new(Self { db: Mutex::new(db), pictures: pictures::Pictures::new(dir.join("pochettes"))?, scan: Default::default(), phones, web: Default::default(), news: Default::default(), links: link::Links::new(dir), vault });
        web::load(&core)?;
        Ok(core)
    }

    /// Reprend l'envoi de la musique en ligne, si la personne l'a voulu. `brake` : ce qui doit le faire patienter.
    pub fn resume_web(self: &Arc<Self>, brake: Brake) {
        self.web.set_brake(brake);
        web::resume(self);
    }
    /// Pour les essais : un autre hébergeur que le vrai, et la place qu'il offre, en octets.
    pub fn use_host(&self, url: &str, room: u64) {
        self.web.use_host(url, room);
    }
    /// Vrai si de la musique part en ligne en ce moment : le PC ne doit pas s'endormir.
    pub fn is_sending(&self) -> bool {
        web::is_sending(self)
    }
    /// Vrai si Platine a de quoi faire sans sa fenêtre : servir des iPhone, ou tenir la copie en ligne à jour.
    pub fn stays(&self) -> bool {
        self.serves_phones() || web::is_on(self)
    }

    /// Se tient au courant des nouvelles versions de Platine. `mine` : celle-ci. `dir` : où ranger la suivante.
    /// `page` : pour les essais, une autre page que celle du projet.
    pub fn follow_news(self: &Arc<Self>, mine: &str, dir: &Path, page: Option<String>) {
        news::follow(self, mine, dir, page);
    }
    /// La version suivante et son installateur, s'il est arrivé, et que la personne laisse Platine se mettre à jour tout seul.
    pub fn next_version(&self, only_if_auto: bool) -> Option<(String, PathBuf)> {
        (!only_if_auto || news::is_auto(self)).then(|| news::ready(self))?
    }
    /// Vrai si un son est en train d'arriver depuis un lien : ce n'est pas le moment de se relancer.
    pub fn is_adding(&self) -> bool {
        link::is_busy(self)
    }
    /// Pour les essais : une autre adresse que YouTube, et parfois un autre outil pour lire les liens.
    pub fn use_link_site(&self, tool: Option<&Path>, url: &str) {
        self.links.use_other(tool, url);
    }
    /// L'appli de l'iPhone, téléchargée dans ce dossier.
    pub fn phone_app(&self, dir: &Path) -> Res<PathBuf> {
        news::phone_app(self, dir)
    }

    /// Rouvre la porte aux iPhone déjà autorisés, si elle était ouverte.
    pub fn resume_phones(self: &Arc<Self>) -> Res<()> {
        phone::resume(self)
    }
    /// Coupe la musique des iPhone, en partant.
    pub fn stop_phones(&self) {
        phone::stop(self);
    }
    /// Vrai si des iPhone peuvent se connecter : Platine doit alors rester là, même sans fenêtre.
    pub fn serves_phones(&self) -> bool {
        phone::is_open(self)
    }
    /// Vrai si un iPhone écoute en ce moment : le PC ne doit pas s'endormir.
    pub fn plays_for_phones(&self) -> bool {
        phone::is_listening(self)
    }

    /// Cherche ce qui a changé dans les dossiers, en tâche de fond.
    pub fn refresh(self: &Arc<Self>) {
        scan::start(self);
    }

    /// La même chose, mais pas plus d'une fois toutes les dix minutes : le disque a le droit de dormir.
    fn refresh_if_old(self: &Arc<Self>) {
        if self.scan.is_old() {
            self.refresh();
        }
    }

    /// Tout ce que l'écran peut demander, par son nom.
    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Res<Value> {
        let done = |()| Value::Null;
        // Ce qui change se retrouvera en ligne. Une note, elle, n'est que pour cet écran : pendant la lecture, il y en a une toutes les cinq secondes.
        if (name.starts_with("set_") && name != "set_note") || name.ends_with("_playlist") || name == "count_play" {
            self.web.touch();
        }
        Ok(match name {
            "library" => serde_json::to_value(library::read(self)?)?,
            "scan_status" => serde_json::to_value(self.scan.status())?,
            "rescan" => done(self.refresh()),
            "add_folder" => done(library::add_folder(self, &arg::<String>(args, "path")?)?),
            "remove_folder" => done(library::remove_folder(self, &arg::<String>(args, "path")?)?),
            "set_favorite" => done(library::set_favorite(self, arg(args, "id")?, arg(args, "on")?)?),
            "create_playlist" => json!(library::create_playlist(self, &arg::<String>(args, "name")?, &arg::<Vec<i64>>(args, "tracks")?)?),
            "rename_playlist" => done(library::rename_playlist(self, arg(args, "id")?, &arg::<String>(args, "name")?)?),
            "delete_playlist" => done(library::delete_playlist(self, arg(args, "id")?)?),
            "set_playlist" => done(library::set_playlist(self, arg(args, "id")?, &arg::<Vec<i64>>(args, "tracks")?)?),
            "add_to_playlist" => done(library::add_to_playlist(self, arg(args, "id")?, &arg::<Vec<i64>>(args, "tracks")?)?),
            "count_play" => done(library::count_play(self, arg(args, "id")?)?),
            "get_note" => serde_json::to_value(library::get_note(self, &arg::<String>(args, "key")?)?)?,
            "set_note" => done(library::set_note(self, &arg::<String>(args, "key")?, &arg(args, "value")?)?),
            "phone" => phone::status(self)?,
            "phone_open" => done(phone::open(self)?),
            "phone_close" => done(phone::close(self)?),
            "phone_invite" => done(phone::invite(self)?),
            "phone_cancel" => done(phone::cancel(self)),
            "phone_forget" => done(phone::forget(self, &arg::<String>(args, "id")?)?),
            "web" => web::status(self)?,
            "web_link" => done(web::link(self, &arg::<String>(args, "id")?, &arg::<String>(args, "secret")?)?),
            "web_pause" => done(web::pause(self, arg(args, "on")?)?),
            "web_forget" => json!(web::forget(self)?),
            "web_clean" => done(web::clean(self)?),
            "links" => link::status(self)?,
            "link_add" => json!(link::add(self, &arg::<String>(args, "url")?)?),
            "link_stop" => done(link::stop(self, arg(args, "id")?)), // sans numéro : tous
            "update" => news::status(self),
            "update_look" => {
                news::look(self)?;
                news::status(self)
            }
            "update_auto" => done(library::set_note(self, "updates", &library::Note(json!(arg::<bool>(args, "on")?)))?),
            "is_there" => json!(self.path_of(arg(args, "id")?)?.is_file()),
            _ => return Err(Error(format!("Demande inconnue : « {name} »."))),
        })
    }

    pub fn path_of(&self, id: i64) -> Res<PathBuf> {
        let path: Result<String, _> = self.db.lock().query_row("SELECT path FROM tracks WHERE id = ?", [id], |r| r.get(0));
        path.map(Into::into).map_err(|_| "Ce morceau n'est plus dans la bibliothèque.".into())
    }

    fn duration_of(&self, id: i64) -> f64 {
        self.db.lock().query_row("SELECT duration FROM tracks WHERE id = ?", [id], |r| r.get(0)).unwrap_or(0.0)
    }

    /// Où une pochette est rangée sur le disque.
    pub fn picture_file(&self, name: &str) -> Option<PathBuf> {
        self.pictures.place(name, true)
    }

    /// Un morceau ou une pochette, pour l'écran.
    pub fn media(&self, path: &str, range: Option<&str>) -> Reply {
        media::reply(self, path, range)
    }
}
