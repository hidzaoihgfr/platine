//! Les deux outils qui savent lire YouTube : yt-dlp, et Deno, dont il se sert pour comprendre ses pages. Libres tous les deux.
//! Platine ne les contient pas. Il les prend sur leur page officielle la première fois qu'on lui donne un lien, et vérifie leur empreinte.
//! YouTube change souvent : yt-dlp se remet à jour quand il sert, une fois par jour au plus.
use crate::{
    github::{self, Missed, Piece},
    now,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

struct Source {
    name: &'static str,
    page: &'static str,
    /// D'où viennent ses fichiers, et de nulle part ailleurs.
    files: &'static str,
    zip: &'static str,
    exe: &'static str,
    /// Au bout de combien de jours chercher plus récent.
    days: i64,
}
const SOURCES: [Source; 2] = [
    Source {
        name: "yt-dlp",
        page: "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest",
        files: "https://github.com/yt-dlp/yt-dlp/releases/download/",
        zip: if cfg!(windows) { "yt-dlp_win.zip" } else { "yt-dlp_linux.zip" },
        exe: if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp_linux" },
        days: 1,
    },
    Source {
        name: "deno",
        page: "https://api.github.com/repos/denoland/deno/releases/latest",
        files: "https://github.com/denoland/deno/releases/download/",
        zip: if cfg!(windows) { "deno-x86_64-pc-windows-msvc.zip" } else { "deno-x86_64-unknown-linux-gnu.zip" },
        exe: if cfg!(windows) { "deno.exe" } else { "deno" },
        days: 60,
    },
];

/// Ce qui est déjà là : la version de chaque outil, et la dernière fois qu'on a regardé s'il y avait mieux.
#[derive(Serialize, Deserialize, Default)]
struct Shelf(HashMap<String, (String, i64)>);

impl Shelf {
    fn read(dir: &Path) -> Self {
        fs::read(dir.join("outils.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn write(&self, dir: &Path) {
        let _ = fs::create_dir_all(dir).and_then(|()| fs::write(dir.join("outils.json"), serde_json::to_vec(self).unwrap_or_default()));
    }
    fn exe(&self, dir: &Path, s: &Source) -> Option<PathBuf> {
        let (version, _) = self.0.get(s.name)?;
        Some(dir.join(format!("{}-{version}", s.name)).join(s.exe)).filter(|f| f.is_file())
    }
}

pub struct Tools {
    pub reader: PathBuf,
    pub deno: Option<PathBuf>,
}

pub fn are_here(dir: &Path) -> bool {
    let shelf = Shelf::read(dir);
    SOURCES.iter().all(|s| shelf.exe(dir, s).is_some())
}

/// Les outils, prêts à servir. `again` : YouTube a changé, et celui d'hier ne suffit plus. Dit aussi si quelque chose est nouveau.
pub fn ready(dir: &Path, again: bool, step: &mut dyn FnMut(f32) -> bool) -> Result<(Tools, bool), Missed> {
    let mut shelf = Shelf::read(dir);
    let mut wanted: Vec<(&Source, String, Piece)> = vec![];
    for s in &SOURCES {
        let here = shelf.exe(dir, s).is_some();
        let old = shelf.0.get(s.name).is_none_or(|(_, at)| now() - at > s.days * 86_400_000);
        if here && !old && !(again && s.name == "yt-dlp") {
            continue;
        }
        // Sans réponse, celui qui est là fera l'affaire.
        let page = match github::latest(s.page) {
            Ok(p) => p,
            Err(_) if here => continue,
            Err(e) => return Err(e),
        };
        let (Some(version), Some(piece)) = (page["tag_name"].as_str(), github::piece(&page, s.zip, s.files)) else {
            if here { continue } else { return Err(Missed::Away) }
        };
        if here && shelf.0.get(s.name).is_some_and(|(v, _)| v == version) {
            shelf.0.insert(s.name.into(), (version.into(), now()));
        } else {
            wanted.push((s, version.into(), piece));
        }
    }
    shelf.write(dir);
    let whole: u64 = wanted.iter().map(|(_, _, p)| p.size).sum();
    let (mut before, fresh) = (0, !wanted.is_empty());
    for (s, version, piece) in wanted {
        let zip = dir.join(s.zip);
        github::fetch(&piece, &zip, &mut |part| step((before as f32 + part * piece.size as f32) / whole as f32))?;
        before += piece.size;
        let (part, to) = (dir.join(format!("{}.part", s.name)), dir.join(format!("{}-{version}", s.name)));
        let _ = fs::remove_dir_all(&part);
        let _ = fs::remove_dir_all(&to);
        let done = unzip(&zip, &part).and_then(|()| fs::rename(&part, &to));
        let _ = fs::remove_file(&zip);
        done?;
        shelf.0.insert(s.name.into(), (version, now()));
        shelf.write(dir);
        // Les versions d'avant ne servent plus.
        for d in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if d != to && d.is_dir() && d.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{}-", s.name))) {
                let _ = fs::remove_dir_all(d);
            }
        }
    }
    let [reader, deno] = [0, 1].map(|i| shelf.exe(dir, &SOURCES[i]));
    // À peine rangé, et déjà plus là : un antivirus est passé.
    Ok((Tools { reader: reader.ok_or(Missed::Barred)?, deno }, fresh))
}

fn unzip(from: &Path, to: &Path) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(from)?)?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        // Un nom qui sortirait du dossier n'est pas suivi.
        let Some(name) = f.enclosed_name() else { continue };
        let out = to.join(name);
        if f.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(d) = out.parent() {
            fs::create_dir_all(d)?;
        }
        io::copy(&mut f, &mut File::create(&out)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&out, fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn unzips_and_stays_inside() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("outil.zip");
        let mut z = zip::ZipWriter::new(File::create(&file).unwrap());
        for (name, text) in [("yt-dlp.exe", "un"), ("_internal/base.zip", "deux"), ("../dehors.txt", "trois")] {
            z.start_file(name, SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let to = tmp.path().join("dedans");
        unzip(&file, &to).unwrap();
        assert_eq!((fs::read_to_string(to.join("yt-dlp.exe")).unwrap(), fs::read_to_string(to.join("_internal/base.zip")).unwrap()), ("un".into(), "deux".into()));
        assert!(!tmp.path().join("dehors.txt").exists());
    }
}
