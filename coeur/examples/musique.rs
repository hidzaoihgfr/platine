//! Fabrique une petite bibliothèque inventée pour les essais : de vrais fichiers, très courts, de tous les formats.
//! Usage : musique <dossier à créer>
use image::{DynamicImage, Rgb, RgbImage};
use lofty::{
    config::WriteOptions,
    file::{AudioFile, TaggedFileExt},
    picture::{MimeType, Picture, PictureType},
    tag::{Accessor, ItemKey, Tag},
};
use std::{fs, io::Cursor, path::Path};

const ALBUMS: [(&str, &str, u32, &[&str]); 5] = [
    ("Marée haute", "Nora Velin", 2021, &["Premier rivage", "Sel et lumière", "Les bouées"]),
    ("Porte du sud", "Les Arcades", 2018, &["Midi aux arcades", "Ocre", "La place vide", "Brique après brique"]),
    ("Deux lunes", "Milo Sand", 2023, &["Éclipse", "Orbite basse", "Apogée"]),
    ("Jardin d'hiver", "Ana Corail", 2020, &["Serre chaude", "Bouture", "Lierre", "Rosée"]),
    ("Été double", "Solane", 2024, &["Mars en été", "Juillet encore", "Piscine vide", "Septembre non"]),
];

fn main() {
    let out = std::env::args().nth(1).expect("usage : musique <dossier>");
    let sounds = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sons");
    for (a, (album, artist, year, titles)) in ALBUMS.iter().enumerate() {
        let dir = Path::new(&out).join(artist).join(album);
        fs::create_dir_all(&dir).unwrap();
        for (i, title) in titles.iter().enumerate() {
            let kind = ["mp3", "flac", "ogg", "opus"][(a + i) % 4];
            let to = dir.join(format!("{:02} {title}.{kind}", i + 1));
            fs::copy(sounds.join(format!("son.{kind}")), &to).unwrap();
            write(&to, title, artist, Some((album, *year, i as u32 + 1)), Some(cover(a)));
        }
    }
    // Un long morceau de huit méga-octets, pour avancer et reculer dedans : il arrive à l'écran en plusieurs bouts.
    let long = Path::new(&out).join("Oriane K/Cercle lent");
    fs::create_dir_all(&long).unwrap();
    let to = long.join("01 Spirale.wav");
    fs::write(&to, wav(90)).unwrap();
    write(&to, "Spirale", "Oriane K", Some(("Cercle lent", 2022, 1)), None);
    // Un morceau sans étiquettes, et un autre hors album.
    fs::create_dir_all(Path::new(&out).join("Divers")).unwrap();
    fs::copy(sounds.join("nu.opus"), Path::new(&out).join("Divers/Radio Lointaine - Interférences.opus")).unwrap();
    let to = Path::new(&out).join("Divers/seul.mp3");
    fs::copy(sounds.join("son.mp3"), &to).unwrap();
    write(&to, "Quai désert", "Port-Neuf feat. Milo Sand", None, None);
}

fn write(file: &Path, title: &str, artist: &str, album: Option<(&str, u32, u32)>, picture: Option<Vec<u8>>) {
    let mut f = lofty::read_from_path(file).unwrap();
    let kind = f.primary_tag_type();
    f.clear();
    let mut t = Tag::new(kind);
    t.set_title(title.into());
    t.set_artist(artist.into());
    if let Some((album, year, n)) = album {
        t.set_album(album.into());
        t.set_track(n);
        t.insert_text(ItemKey::RecordingDate, year.to_string());
    }
    if let Some(p) = picture {
        t.push_picture(Picture::unchecked(p).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build());
    }
    f.insert_tag(t);
    f.save_to_path(file, WriteOptions::default()).unwrap();
}

/// Une pochette simple, reconnaissable d'un album à l'autre.
fn cover(n: usize) -> Vec<u8> {
    let [back, front] = [[[15, 107, 124], [255, 217, 160]], [[244, 183, 63], [200, 64, 31]], [[91, 63, 208], [255, 143, 168]], [[239, 90, 122], [92, 16, 56]], [[255, 156, 107], [125, 31, 75]]][n];
    let image = RgbImage::from_fn(600, 600, |x, y| {
        let (dx, dy) = (x as i32 - 380, y as i32 - 230);
        Rgb(if dx * dx + dy * dy < 120 * 120 || y > 420 + (x / 9) % 40 { front } else { back })
    });
    let mut out = vec![];
    DynamicImage::ImageRgb8(image).write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg).unwrap();
    out
}

/// Un son doux, en qualité CD.
fn wav(seconds: u32) -> Vec<u8> {
    const RATE: u32 = 44_100;
    let n = RATE * seconds * 2;
    let mut w = vec![];
    for part in [&b"RIFF"[..], &(36 + n).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &RATE.to_le_bytes(), &(RATE * 2).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &n.to_le_bytes()] {
        w.extend_from_slice(part);
    }
    w.extend((0..RATE * seconds).flat_map(|i| ((9000.0 * (i as f32 * 220.0 * std::f32::consts::TAU / RATE as f32).sin()) as i16).to_le_bytes()));
    w
}
