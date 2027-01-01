//! Les chansons d'osu! : un dossier par chanson, où un fichier « .osu » dit laquelle des musiques est la bonne.
//! Le reste (bruits de frappe, effets) n'est pas de la musique.
use std::{fs::File, io::Read, path::Path};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Song {
    pub audio: String,
    pub title: String,
    pub artist: String,
    pub background: Option<String>,
}

/// Les chansons annoncées par les fichiers « .osu » d'un dossier, chacune une seule fois.
pub fn songs<'a>(files: impl Iterator<Item = &'a Path>) -> Vec<Song> {
    let mut all: Vec<Song> = vec![];
    for f in files {
        let Some(s) = read(f) else { continue };
        match all.iter_mut().find(|k| k.audio.eq_ignore_ascii_case(&s.audio)) {
            Some(known) => known.background = known.background.take().or(s.background),
            None => all.push(s),
        }
    }
    all
}

fn read(file: &Path) -> Option<Song> {
    // Tout ce qui nous intéresse est au début : la suite décrit le jeu, note par note.
    let mut bytes = vec![];
    File::open(file).ok()?.take(128 * 1024).read_to_end(&mut bytes).ok()?;
    parse(&String::from_utf8_lossy(&bytes))
}

fn parse(text: &str) -> Option<Song> {
    let (mut s, mut section) = (Song::default(), "");
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
            if matches!(section, "TimingPoints" | "HitObjects") {
                break;
            }
        } else if section == "Events" {
            if s.background.is_none() && (line.starts_with("0,") || line.starts_with("Background,")) {
                let name = line.splitn(3, ',').nth(2)?;
                let name = if let Some(quoted) = name.strip_prefix('"') { quoted.split('"').next() } else { name.split(',').next() };
                s.background = name.map(str::trim).filter(|n| !n.is_empty()).map(Into::into);
            }
        } else if let Some((key, value)) = line.split_once(':') {
            let value = value.trim();
            match (section, key.trim()) {
                ("General", "AudioFilename") => s.audio = value.into(),
                ("Metadata", "Title") => s.title = value.into(),
                ("Metadata", "Artist") => s.artist = value.into(),
                _ => {}
            }
        }
    }
    (!s.audio.is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "osu file format v14\r\n\r\n[General]\r\nAudioFilename: audio.mp3\r\nAudioLeadIn: 0\r\n\r\n[Metadata]\r\nTitle:Ma chanson: la suite\r\nTitleUnicode:私の歌\r\nArtist:Quelqu'un\r\n\r\n[Events]\r\n//Background and Video events\r\nVideo,0,\"clip.avi\"\r\n0,0,\"fond, bleu.jpg\",0,0\r\n\r\n[TimingPoints]\r\n0,300,4\r\n[HitObjects]\r\nAudioFilename: faux.mp3\r\n";

    #[test]
    fn a_beatmap() {
        assert_eq!(parse(MAP), Some(Song { audio: "audio.mp3".into(), title: "Ma chanson: la suite".into(), artist: "Quelqu'un".into(), background: Some("fond, bleu.jpg".into()) }));
        assert_eq!(parse("[General]\nAudioLeadIn: 0"), None);
        assert_eq!(parse(""), None);
    }
}
