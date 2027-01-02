//! Ce qu'un morceau dit de lui-même : titre, artiste, album, durée, pochette.
use crate::names;
use lofty::{
    config::{ParseOptions, ParsingMode},
    file::{AudioFile, FileType, TaggedFile, TaggedFileExt},
    mp4::{Mp4Codec, Mp4File},
    picture::PictureType,
    probe::Probe,
    tag::{ItemKey, Tag},
};
use std::{fs, io::Seek, path::Path};

/// Les formats que le lecteur sait jouer, et ce qu'il faut lui annoncer.
pub const PLAYED: [(&str, &str); 8] = [
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("flac", "audio/flac"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("wav", "audio/wav"),
];
/// De la musique aussi, mais que le lecteur ne sait pas jouer : on le dit, plutôt que de la passer sous silence.
pub const NOT_PLAYED: [&str; 10] = ["wma", "aif", "aiff", "ape", "wv", "mpc", "dsf", "dff", "m4p", "alac"];

pub fn extension(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Sound {
    pub title: String,
    /// Vrai si le fichier dit lui-même son titre. Sinon, il vient du nom du fichier, et change avec lui.
    pub named: bool,
    /// Vide : artiste inconnu.
    pub artist: String,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<u32>,
    pub duration: f64,
    pub picture: Option<Vec<u8>>,
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    /// Abîmé, vide, ou pas de la musique.
    Unreadable,
    /// En bon état, mais dans un format que le lecteur ne joue pas.
    Format,
    /// Un bruit de quelques secondes, sans titre ni artiste : un effet sonore, pas un morceau.
    Noise,
}

pub fn read(path: &Path) -> Result<Sound, Refused> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    // Un fichier tordu peut faire trébucher la lecture : il ne doit pas arrêter les autres.
    let opened = std::panic::catch_unwind(|| open(path)).unwrap_or(None);
    let Some((file, played)) = opened else {
        // Étiquettes illisibles, mais peut-être un son intact : au lecteur de juger, sauf si le fichier est vide.
        let size = fs::metadata(path).map_or(0, |m| m.len());
        let guess = names::guess(&stem);
        return if size < 32 * 1024 { Err(Refused::Unreadable) } else { Ok(Sound { title: guess.title, artist: guess.artist.unwrap_or_default(), track: guess.track, ..Default::default() }) };
    };
    if !played {
        return Err(Refused::Format);
    }
    let mut tags: Vec<&Tag> = file.primary_tag().into_iter().collect();
    tags.extend(file.tags().iter().filter(|t| Some(t.tag_type()) != file.primary_tag().map(Tag::tag_type)));
    let text = |keys: &[ItemKey]| keys.iter().find_map(|k| tags.iter().find_map(|t| joined(t, *k)));

    let duration = file.properties().duration().as_secs_f64();
    let (title, artist, album) = (text(&[ItemKey::TrackTitle]), text(&[ItemKey::TrackArtist, ItemKey::TrackArtists]), text(&[ItemKey::AlbumTitle]));
    if duration > 0.0 && duration < 10.0 && title.is_none() && artist.is_none() && album.is_none() {
        return Err(Refused::Noise);
    }
    let (guess, named) = (names::guess(&stem), title.is_some());
    let title = title.unwrap_or_else(|| match (&artist, &guess.artist) {
        // « Artiste - Titre » : l'artiste n'est retiré du titre que s'il s'agit bien de lui.
        (Some(a), Some(g)) if a.to_lowercase() != g.to_lowercase() => format!("{g} - {}", guess.title),
        _ => guess.title.clone(),
    });
    Ok(Sound {
        title,
        named,
        artist: artist.or(guess.artist).unwrap_or_default(),
        album,
        album_artist: text(&[ItemKey::AlbumArtist]),
        track: text(&[ItemKey::TrackNumber]).and_then(number).or(guess.track).filter(|&n| n > 0),
        disc: text(&[ItemKey::DiscNumber]).and_then(number).filter(|&n| n > 0),
        year: [ItemKey::RecordingDate, ItemKey::Year, ItemKey::OriginalReleaseDate, ItemKey::ReleaseDate].iter().find_map(|k| year(&text(&[*k])?)),
        duration,
        picture: picture(&tags),
    })
}

/// Le fichier, et si le lecteur sait le jouer.
fn open(path: &Path) -> Option<(TaggedFile, bool)> {
    let options = ParseOptions::new().parsing_mode(ParsingMode::Relaxed);
    let probe = Probe::open(path).ok()?.options(options).guess_file_type().ok()?;
    let kind = probe.file_type()?;
    if kind == FileType::Mp4 {
        // Un « .m4a » contient souvent de l'AAC, parfois de l'Apple Lossless, que le lecteur ne joue pas.
        let mut reader = probe.into_inner();
        reader.rewind().ok()?;
        let file = Mp4File::read_from(&mut reader, options).ok()?;
        let played = file.properties().codec() != Some(Mp4Codec::ALAC);
        return Some((file.into(), played));
    }
    let played = matches!(kind, FileType::Mpeg | FileType::Aac | FileType::Flac | FileType::Vorbis | FileType::Opus | FileType::Wav);
    Some((probe.read().ok()?, played))
}

/// Plusieurs artistes dans le même morceau : « Un; Deux ». L'écran les sépare, puis les montre avec des virgules.
fn joined(tag: &Tag, key: ItemKey) -> Option<String> {
    let mut all: Vec<String> = vec![];
    for s in tag.get_strings(key).flat_map(|s| s.split('\0')) {
        let s: String = s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').split_whitespace().collect::<Vec<_>>().join(" ");
        if !s.is_empty() && !all.contains(&s) {
            all.push(s);
        }
    }
    (!all.is_empty()).then(|| all.join("; "))
}

/// « 2 », « 02 » ou « 2/8 ».
fn number(s: String) -> Option<u32> {
    s.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// « 2004-05-12 », « 2004 », « 12/05/2004 » : les quatre chiffres de l'année.
fn year(date: &str) -> Option<u32> {
    date.split(|c: char| !c.is_ascii_digit()).filter(|p| p.len() == 4 || p.len() == 8).find_map(|p| p[..4].parse().ok()).filter(|y| (1000..3000).contains(y))
}

fn picture(tags: &[&Tag]) -> Option<Vec<u8>> {
    let all = || tags.iter().flat_map(|t| t.pictures()).filter(|p| !p.data().is_empty());
    all().find(|p| p.pic_type() == PictureType::CoverFront).or_else(|| all().next()).map(|p| p.data().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years() {
        for (date, y) in [("2004-05-12", Some(2004)), ("2004", Some(2004)), ("12/05/2004", Some(2004)), ("20040512", Some(2004)), ("0000", None), ("", None), ("été", None), ("99", None)] {
            assert_eq!(year(date), y, "{date}");
        }
    }
}
