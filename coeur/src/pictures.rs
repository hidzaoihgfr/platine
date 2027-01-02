//! Les pochettes : réduites une fois pour toutes, et rangées sous l'empreinte de l'image d'origine.
//! Deux tailles : la grande pour les albums, la petite pour les lignes des listes.
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageReader, Limits};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

const BIG: u32 = 800;
const SMALL: u32 = 128;
/// Au-delà, ce n'est plus une pochette.
const MAX_BYTES: u64 = 40 * 1024 * 1024;

pub struct Pictures {
    dir: PathBuf,
    /// Un album entier porte souvent la même image : elle n'est réduite qu'une fois, même si dix morceaux arrivent ensemble.
    seen: Mutex<HashMap<String, Arc<OnceLock<bool>>>>,
}

impl Pictures {
    pub fn new(dir: PathBuf) -> std::io::Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self { dir, seen: Default::default() })
    }

    /// Range une image et rend son nom, ou rien si elle est illisible.
    pub fn keep(&self, bytes: &[u8]) -> Option<String> {
        if bytes.is_empty() {
            return None;
        }
        let name: String = Sha256::digest(bytes).iter().take(12).map(|b| format!("{b:02x}")).collect();
        let once = self.seen.lock().entry(name.clone()).or_default().clone();
        once.get_or_init(|| self.file(&name, true).is_file() && self.file(&name, false).is_file() || self.make(&name, bytes).is_some()).then_some(name)
    }

    pub fn keep_file(&self, file: &Path) -> Option<String> {
        if fs::metadata(file).ok()?.len() > MAX_BYTES {
            return None;
        }
        self.keep(&fs::read(file).ok()?)
    }

    fn make(&self, name: &str, bytes: &[u8]) -> Option<()> {
        let image = decode(bytes)?;
        let big = shrink(&image, BIG);
        self.write(&self.file(name, false), &shrink(&big, SMALL), 82)?;
        self.write(&self.file(name, true), &big, 86)
    }

    /// Écrit à côté puis renomme : une image n'existe jamais à moitié.
    fn write(&self, to: &Path, image: &DynamicImage, quality: u8) -> Option<()> {
        let out = jpeg(image, quality)?;
        let part = to.with_extension(format!("{:?}.part", std::thread::current().id()).replace(['(', ')'], ""));
        fs::write(&part, out).ok()?;
        fs::rename(&part, to).ok()
    }

    fn file(&self, name: &str, big: bool) -> PathBuf {
        self.dir.join(format!("{name}{}.jpg", if big { "" } else { "-p" }))
    }

    /// Le fichier demandé par l'écran : « empreinte » ou « empreinte-p ». Rien d'autre ne passe.
    pub fn find(&self, asked: &str) -> Option<Vec<u8>> {
        let (name, big) = asked.strip_suffix("-p").map_or((asked, true), |n| (n, false));
        fs::read(self.place(name, big)?).ok()
    }

    /// Où une image est rangée, si ce nom peut en être un.
    pub fn place(&self, name: &str, big: bool) -> Option<PathBuf> {
        (name.len() == 24 && name.bytes().all(|b| b.is_ascii_hexdigit())).then(|| self.file(name, big))
    }

    /// Les images rangées là en ce moment, dans leurs deux tailles.
    pub fn names(&self) -> HashSet<String> {
        let all: HashSet<String> = fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        let whole: HashSet<String> = all.iter().filter_map(|f| f.strip_suffix("-p.jpg")).filter(|n| all.contains(&format!("{n}.jpg"))).map(Into::into).collect();
        // Celle qui n'est plus là devra être refaite, même si on l'a déjà faite depuis le lancement.
        self.seen.lock().retain(|n, _| whole.contains(n));
        whole
    }

    /// Oublie les images dont plus aucun morceau ne se sert.
    pub fn sweep(&self, used: &HashSet<String>) {
        for e in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            let name = file.split(['.', '-']).next().unwrap_or_default();
            if !used.contains(name) && fs::remove_file(e.path()).is_ok() {
                self.seen.lock().remove(name);
            }
        }
    }
}

fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    reader.limits(limits);
    Some(flat(reader.decode().ok()?))
}

fn jpeg(image: &DynamicImage, quality: u8) -> Option<Vec<u8>> {
    let mut out = vec![];
    JpegEncoder::new_with_quality(&mut out, quality).encode_image(image).ok()?;
    Some(out)
}

/// Le milieu d'une vignette de vidéo, en carré : de quoi faire une pochette.
pub fn square(bytes: &[u8]) -> Option<Vec<u8>> {
    let image = decode(bytes)?;
    let (w, h) = (image.width(), image.height());
    // Une vignette 4:3 est celle d'une vidéo large, entre deux bandes noires.
    let side = if w * 3 == h * 4 { h * 3 / 4 } else { w.min(h) };
    jpeg(&shrink(&image.crop_imm((w - side) / 2, (h - side) / 2, side, side), BIG), 88)
}

/// Le JPEG ne connaît pas la transparence : elle devient noire, comme le reste de Platine.
fn flat(image: DynamicImage) -> DynamicImage {
    if !image.color().has_alpha() {
        return DynamicImage::ImageRgb8(image.into_rgb8());
    }
    let rgba = image.into_rgba8();
    DynamicImage::ImageRgb8(image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let over = |c: u8| (c as u32 * a as u32 / 255) as u8;
        image::Rgb([over(r), over(g), over(b)])
    }))
}

fn shrink(image: &DynamicImage, side: u32) -> DynamicImage {
    if image.width().max(image.height()) <= side {
        return image.clone();
    }
    // Une très grande image est d'abord dégrossie : même résultat à l'œil, beaucoup moins de calcul.
    let rough = (image.width().max(image.height()) > side * 3).then(|| image.thumbnail(side * 2, side * 2));
    rough.as_ref().unwrap_or(image).resize(side, side, FilterType::CatmullRom)
}

/// L'image d'un dossier qui a l'air d'être sa pochette. Une image au nom quelconque ne compte que si
/// elle est seule avec quelques morceaux (`few`) : dans un grand dossier en vrac, ce serait une photo.
pub fn of_folder(images: &[PathBuf], few: bool) -> Option<&PathBuf> {
    let stem = |p: &PathBuf| p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    for wanted in ["cover", "folder", "front", "pochette", "album"] {
        if let Some(p) = images.iter().find(|p| stem(p) == wanted) {
            return Some(p);
        }
    }
    images
        .iter()
        .find(|p| stem(p).starts_with("albumart") && stem(p).contains("large"))
        .or_else(|| images.iter().find(|p| ["cover", "front", "pochette"].iter().any(|w| stem(p).contains(w))))
        .or(if images.len() == 1 && few { images.first() } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = vec![];
        let image = image::RgbaImage::from_fn(w, h, |x, _| image::Rgba([x as u8, 80, 200, if x < w / 2 { 255 } else { 0 }]));
        DynamicImage::ImageRgba8(image).write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn kept_once_in_two_sizes() {
        let tmp = tempfile::tempdir().unwrap();
        let p = Pictures::new(tmp.path().join("pochettes")).unwrap();
        let name = p.keep(&png(1600, 900)).unwrap();
        assert_eq!(p.keep(&png(1600, 900)).unwrap(), name);
        let size = |n: &str| image::load_from_memory(&p.find(n).unwrap()).map(|i| (i.width(), i.height())).unwrap();
        assert_eq!(size(&name), (800, 450));
        assert_eq!(size(&format!("{name}-p")), (128, 72));
        assert_eq!(p.keep(b"pas une image"), None);
        assert_eq!(p.keep(b""), None);
        // Une petite image garde sa taille.
        let little = p.keep(&png(60, 60)).unwrap();
        assert_eq!(size(&little), (60, 60));
        // Personne ne sort du dossier des pochettes.
        for bad in ["../biblio", "", "-p", "zzzzzzzzzzzzzzzzzzzzzzzz", "..%2f..%2fbiblio.db"] {
            assert!(p.find(bad).is_none(), "{bad}");
        }
        p.sweep(&HashSet::from([little.clone()]));
        assert!(p.find(&name).is_none() && p.find(&little).is_some());
        // Oubliée, puis retrouvée : elle est refaite.
        assert_eq!(p.keep(&png(1600, 900)).unwrap(), name);
        assert!(p.find(&name).is_some());
    }

    #[test]
    fn squares() {
        let size = |w, h| image::load_from_memory(&square(&png(w, h)).unwrap()).map(|i| (i.width(), i.height())).unwrap();
        assert_eq!((size(1280, 720), size(480, 360), size(300, 900), size(2000, 2000)), ((720, 720), (270, 270), (300, 300), (800, 800)));
        assert_eq!(square(b"rien"), None);
    }

    #[test]
    fn picture_of_a_folder() {
        let pick = |names: &[&str]| of_folder(&names.iter().map(PathBuf::from).collect::<Vec<_>>(), true).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(pick(&["a.jpg", "Folder.jpg", "Cover.PNG"]).as_deref(), Some("Cover.PNG"));
        assert_eq!(pick(&["livret1.jpg", "livret2.jpg"]), None);
        assert_eq!(pick(&["n'importe.jpg"]).as_deref(), Some("n'importe.jpg"));
        assert_eq!(pick(&["AlbumArtSmall.jpg", "AlbumArt_{1}_Large.jpg"]).as_deref(), Some("AlbumArt_{1}_Large.jpg"));
        assert_eq!(pick(&["Album - front.jpg", "dos.jpg"]).as_deref(), Some("Album - front.jpg"));
        assert_eq!(pick(&[]), None);
        assert_eq!(of_folder(&["vacances.jpg".into()], false), None);
    }
}
