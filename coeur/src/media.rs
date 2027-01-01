//! Envoie les morceaux et les pochettes à l'écran. Un morceau part par petits bouts, à la demande :
//! avancer au milieu d'un long mix ne fait pas lire tout le fichier.
use crate::{tags, Core};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// Taille d'un bout. Le lecteur redemande la suite tout seul.
const PIECE: u64 = 1024 * 1024;

#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    fn empty(status: u16) -> Self {
        Self { status, headers: vec![("Access-Control-Allow-Origin", "*".into())], body: vec![] }
    }
}

/// `path` : « /audio/12 », « /pochette/empreinte » ou « /pochette/empreinte-p ».
pub fn reply(core: &Core, path: &str, range: Option<&str>) -> Reply {
    let path = path.trim_start_matches('/');
    if let Some(name) = path.strip_prefix("pochette/") {
        return match core.pictures.find(name) {
            // Le nom est l'empreinte de l'image : elle ne changera jamais.
            Some(body) => Reply { headers: vec![("Content-Type", "image/jpeg".into()), ("Cache-Control", "public, max-age=31536000, immutable".into()), ("Access-Control-Allow-Origin", "*".into())], body, status: 200 },
            None => Reply::empty(404),
        };
    }
    let file = path.strip_prefix("audio/").and_then(|id| id.parse().ok()).and_then(|id| core.path_of(id).ok());
    file.and_then(|f| sound(&f, range).ok()).unwrap_or_else(|| Reply::empty(404))
}

fn sound(path: &Path, range: Option<&str>) -> std::io::Result<Reply> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let kind = tags::PLAYED.iter().find(|(e, _)| *e == tags::extension(path)).map_or("application/octet-stream", |(_, k)| k);
    let mut headers = vec![("Content-Type", kind.to_string()), ("Accept-Ranges", "bytes".into()), ("Cache-Control", "no-store".into()), ("Access-Control-Allow-Origin", "*".into())];
    let Some(range) = range else {
        let mut body = Vec::with_capacity(size as usize);
        file.read_to_end(&mut body)?;
        return Ok(Reply { status: 200, headers, body });
    };
    let Some((from, to)) = bounds(range, size) else {
        headers.push(("Content-Range", format!("bytes */{size}")));
        return Ok(Reply { status: 416, headers, body: vec![] });
    };
    let to = to.min(from + PIECE - 1);
    let mut body = vec![];
    file.seek(SeekFrom::Start(from))?;
    file.take(to - from + 1).read_to_end(&mut body)?;
    headers.push(("Content-Range", format!("bytes {from}-{}/{size}", from + (body.len() as u64).max(1) - 1)));
    Ok(Reply { status: 206, headers, body })
}

/// « bytes=100-200 », « bytes=100- », « bytes=-50 » : premier et dernier octet demandés.
pub fn bounds(range: &str, size: u64) -> Option<(u64, u64)> {
    let (from, to) = range.trim().strip_prefix("bytes=")?.split(',').next()?.trim().split_once('-')?;
    let (from, to) = match (from.trim(), to.trim()) {
        ("", last) => (size.saturating_sub(last.parse().ok()?), size.checked_sub(1)?),
        (from, "") => (from.parse().ok()?, size.checked_sub(1)?),
        (from, to) => (from.parse().ok()?, to.parse::<u64>().ok()?.min(size.checked_sub(1)?)),
    };
    (from <= to && from < size).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        for (range, want) in [
            ("bytes=0-", Some((0, 99))),
            ("bytes=10-19", Some((10, 19))),
            ("bytes=90-500", Some((90, 99))),
            ("bytes=-10", Some((90, 99))),
            ("bytes=-500", Some((0, 99))),
            ("bytes=100-", None),
            ("bytes=20-10", None),
            ("bytes=-0", None),
            ("bytes=", None),
            ("bytes=a-b", None),
            ("octets=0-1", None),
            ("bytes=0-0, 5-9", Some((0, 0))),
        ] {
            assert_eq!(bounds(range, 100), want, "{range}");
        }
        assert_eq!(bounds("bytes=0-", 0), None);
        assert_eq!(bounds("bytes=-5", 0), None);
    }
}
