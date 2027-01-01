//! Le cœur de Platine, sans fenêtre : la bibliothèque, les fichiers et l'envoi des morceaux.
//! L'application Windows s'en sert, les essais aussi, et l'iPhone à travers le réseau de la maison.
mod db;
mod error;
mod library;
mod media;
mod names;
mod osu;
mod phone;
mod pictures;
mod proof;
mod scan;
mod server;
mod tags;

pub use error::{Error, Res};
pub use media::Reply;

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
        std::fs::create_dir_all(dir)?;
        let db = db::open(&dir.join("bibliotheque.db"))?;
        let phones = phone::Phones::load(&db)?;
        Ok(Arc::new(Self { db: Mutex::new(db), pictures: pictures::Pictures::new(dir.join("pochettes"))?, scan: Default::default(), phones }))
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
