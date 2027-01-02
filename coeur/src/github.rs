//! Prendre un fichier sur la page d'un projet GitHub, et s'assurer que c'est bien celui qui y a été déposé.
use crate::{error::is_full, proof, web};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Piece {
    pub url: String,
    pub size: u64,
    /// L'empreinte que GitHub a calculée en recevant le fichier.
    pub digest: String,
}

/// Pourquoi un fichier n'est pas arrivé.
#[derive(Debug, PartialEq)]
pub enum Missed {
    Away,
    /// GitHub compte les demandes de chaque connexion, et n'en accepte que soixante par heure. Une adresse partagée y arrive parfois.
    Busy,
    /// Il est arrivé, mais ce n'est pas lui.
    Spoiled,
    /// On s'est arrêté exprès.
    Stopped,
    /// Il n'y a plus de place.
    Disk,
    /// Windows, ou un antivirus, n'en a pas voulu.
    Barred,
}
impl From<io::Error> for Missed {
    fn from(e: io::Error) -> Self {
        if is_full(&e) { Missed::Disk } else { Missed::Barred }
    }
}

/// Ce que dit la page de la dernière version d'un projet.
pub fn latest(page: &str) -> Result<Value, Missed> {
    let answer = web::agent(page).get(page).set("Accept", "application/vnd.github+json").call();
    answer.map_err(|e| if let ureq::Error::Status(403 | 429, _) = e { Missed::Busy } else { Missed::Away })?.into_json().map_err(|_| Missed::Away)
}

/// Un des fichiers de la page. Venu d'ailleurs que `from`, ou sans empreinte, c'est comme s'il n'y était pas.
pub fn piece(page: &Value, name: &str, from: &str) -> Option<Piece> {
    let a = page["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
    let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(from))?;
    let digest = a["digest"].as_str()?.strip_prefix("sha256:").filter(|d| d.len() == 64)?;
    Some(Piece { url: url.into(), size: a["size"].as_u64()?, digest: digest.to_lowercase() })
}

pub fn is_good(file: &Path, p: &Piece) -> bool {
    let sum = || {
        let (mut f, mut h) = (File::open(file)?, Sha256::new());
        io::copy(&mut f, &mut h)?;
        io::Result::Ok(proof::hex(&h.finalize()))
    };
    file.metadata().is_ok_and(|m| m.len() == p.size) && sum().is_ok_and(|s| s == p.digest)
}

/// Télécharge à côté, vérifie, puis donne son nom au fichier : il n'existe jamais à moitié, ni abîmé.
/// `step` reçoit la part déjà arrivée ; s'il rend faux, tout s'arrête.
pub fn fetch(p: &Piece, to: &Path, step: &mut dyn FnMut(f32) -> bool) -> Result<(), Missed> {
    if is_good(to, p) {
        return Ok(());
    }
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = to.with_extension("part");
    let r = take(p, &part, step).and_then(|()| if is_good(&part, p) { Ok(fs::rename(&part, to)?) } else { Err(Missed::Spoiled) });
    if r.is_err() {
        let _ = fs::remove_file(&part);
    }
    r
}

fn take(p: &Piece, to: &Path, step: &mut dyn FnMut(f32) -> bool) -> Result<(), Missed> {
    let mut body = web::agent(&p.url).get(&p.url).call().map_err(|_| Missed::Away)?.into_reader().take(p.size + 1);
    let mut file = File::create(to)?;
    let (mut buf, mut here) = (vec![0; 64 * 1024], 0);
    loop {
        let n = body.read(&mut buf).map_err(|_| Missed::Away)?;
        if n == 0 {
            return Ok(file.sync_all()?);
        }
        file.write_all(&buf[..n])?;
        here += n as u64;
        if !step(here as f32 / p.size.max(1) as f32) {
            return Err(Missed::Stopped);
        }
    }
}
