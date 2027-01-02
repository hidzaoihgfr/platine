//! Du son de YouTube (AAC, dans un fichier « .m4a ») à un MP3 que tout sait lire.
use crate::{error::Res, Error};
use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, MonoPcm, Quality};
use std::{
    fs::{self, File},
    io::{BufWriter, Cursor, Read, Seek, SeekFrom, Write},
    mem::MaybeUninit,
    path::Path,
};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error as Bad,
    formats::{probe::Hint, TrackType},
    io::{MediaSource, MediaSourceStream},
};

fn no(_: impl std::fmt::Debug) -> Error {
    "Ce son ne se laisse pas convertir.".into()
}

/// YouTube ne donne parfois une vidéo que pour la diffuser : des paquets de 188 octets, image et son mêlés (« MPEG-TS »).
const PACKET: usize = 188;
fn is_wrapped(head: &[u8]) -> bool {
    head.len() > PACKET && head[0] == 0x47 && head[PACKET] == 0x47
}

/// Rend le son seul, sorti de cet emballage.
fn unwrap(bytes: &[u8]) -> Option<Vec<u8>> {
    let pair = |b: &[u8], at: usize| Some((*b.get(at)? as usize) << 8 | *b.get(at + 1)? as usize);
    let (mut index, mut voice, mut out) = (None, None, vec![]);
    for p in bytes.chunks_exact(PACKET).filter(|p| p[0] == 0x47) {
        let (first, id) = (p[1] & 0x40 != 0, pair(p, 1)? & 0x1FFF);
        // Un petit en-tête facultatif précède parfois le contenu.
        let from = match p[3] >> 4 & 3 {
            1 => 4,
            3 => 5 + p[4] as usize,
            _ => continue,
        };
        let Some(body) = p.get(from..) else { continue };
        // Une table commence par un décalage, puis sa longueur ; les quatre derniers octets la vérifient.
        let table = || {
            let t = body.get(1 + *body.first()? as usize..)?;
            t.get(..(3 + (pair(t, 1)? & 0xFFF)).checked_sub(4)?)
        };
        if Some(id) == voice {
            // Le début d'un groupe porte son heure : elle ne fait pas partie du son.
            let skip = if first && body.starts_with(&[0, 0, 1]) { 9 + *body.get(8).unwrap_or(&0) as usize } else { 0 };
            out.extend_from_slice(body.get(skip..).unwrap_or_default());
        } else if first && id == 0 && index.is_none() {
            // La première table dit où est celle du programme.
            index = table().and_then(|t| t.get(8..)?.chunks_exact(4).find(|e| e[0] != 0 || e[1] != 0).and_then(|e| pair(e, 2))).map(|n| n & 0x1FFF);
        } else if first && Some(id) == index && voice.is_none() {
            // La seconde dit ce que contient chaque voie : 15, c'est de l'AAC.
            voice = table().and_then(|t| {
                let mut at = 12 + (pair(t, 10)? & 0xFFF);
                while let (Some(kind), Some(id), Some(more)) = (t.get(at), pair(t, at + 1), pair(t, at + 3)) {
                    if *kind == 0x0F {
                        return Some(id & 0x1FFF);
                    }
                    at += 5 + (more & 0xFFF);
                }
                None
            });
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Convertit un morceau. YouTube le donne en 128 kbit/s : à 192, le MP3 n'y perd rien qui s'entende.
/// `step` reçoit les secondes déjà faites ; s'il rend faux, tout s'arrête.
pub fn to_mp3(from: &Path, to: &Path, step: &mut dyn FnMut(f64) -> bool) -> Res<()> {
    let mut head = vec![];
    File::open(from)?.take(PACKET as u64 + 1).read_to_end(&mut head)?;
    // Un mix de plusieurs heures n'a pas à tenir en mémoire : seul l'emballage à défaire se lit d'un coup.
    let (source, kind): (Box<dyn MediaSource>, _) = match if is_wrapped(&head) { unwrap(&fs::read(from)?) } else { None } {
        Some(sound) => (Box::new(Cursor::new(sound)), "aac"),
        None => (Box::new(File::open(from)?), "m4a"),
    };
    let source = MediaSourceStream::new(source, Default::default());
    let mut file = symphonia::default::get_probe().probe(Hint::new().with_extension(kind), source, Default::default(), Default::default()).map_err(no)?;
    let track = file.default_track(TrackType::Audio).ok_or_else(|| no(()))?;
    let (id, params) = (track.id, track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| no(()))?.clone());
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(&params, &AudioDecoderOptions::default()).map_err(no)?;

    let mut out = BufWriter::new(File::create(to)?);
    let mut encoder = None;
    let (mut pcm, mut mp3): (Vec<f32>, Vec<u8>) = Default::default();
    let mut samples = 0.0;
    loop {
        let packet = match file.next_packet() {
            Ok(Some(p)) if p.track_id == id => p,
            Ok(Some(_)) => continue,
            Ok(None) => break,
            Err(e) => return Err(no(e)),
        };
        let sound = match decoder.decode(&packet) {
            Ok(s) => s,
            // Un instant abîmé ne gâche pas le reste.
            Err(Bad::DecodeError(_)) => continue,
            Err(e) => return Err(no(e)),
        };
        let (rate, voices) = (sound.spec().rate(), sound.spec().channels().count());
        if sound.samples_interleaved() == 0 || voices == 0 {
            continue;
        }
        let encoder = match &mut encoder {
            Some(e) => e,
            none => {
                let b = Builder::new().ok_or_else(|| no(()))?.with_num_channels(voices.min(2) as u8).map_err(no)?.with_sample_rate(rate).map_err(no)?;
                none.insert(b.with_brate(Bitrate::Kbps192).map_err(no)?.with_quality(Quality::NearBest).map_err(no)?.build().map_err(no)?)
            }
        };
        pcm.resize(sound.samples_interleaved(), 0.0);
        sound.copy_to_slice_interleaved(&mut pcm);
        let long = pcm.len() / voices;
        mp3.clear();
        mp3.reserve(mp3lame_encoder::max_required_buffer_size(long));
        let wrote = if voices == 1 {
            encoder.encode(MonoPcm(&pcm), mp3.spare_capacity_mut())
        } else {
            // Au-delà de deux voies, les deux de devant.
            let (left, right): (Vec<f32>, Vec<f32>) = pcm.chunks_exact(voices).map(|c| (c[0], c[1])).unzip();
            encoder.encode(DualPcm { left: &left, right: &right }, mp3.spare_capacity_mut())
        };
        // L'encodeur vient d'écrire exactement ces octets-là.
        unsafe { mp3.set_len(wrote.map_err(no)?) };
        out.write_all(&mp3)?;
        samples += long as f64;
        if !step(samples / rate as f64) {
            return Err("Arrêté.".into());
        }
    }
    let mut encoder = encoder.ok_or_else(|| no(()))?;
    mp3.clear();
    mp3.reserve(mp3lame_encoder::max_required_buffer_size(0).max(7200));
    let wrote = encoder.flush::<FlushNoGap>(mp3.spare_capacity_mut()).map_err(no)?;
    unsafe { mp3.set_len(wrote) };
    out.write_all(&mp3)?;
    // La première trame dit la durée exacte. Sa place était gardée depuis le début.
    let mut head = [MaybeUninit::<u8>::uninit(); 4096];
    if let Some(n) = encoder.lame_tag_encode(&mut head) {
        let head: Vec<u8> = head[..n.get()].iter().map(|b| unsafe { b.assume_init() }).collect();
        out.seek(SeekFrom::Start(0))?;
        out.write_all(&head)?;
    }
    Ok(out.flush()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::file::AudioFile;

    fn sample(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/liens").join(name)
    }

    /// Trois secondes, telles que YouTube les donne : coupées en morceaux, ou mêlées à l'image comme pour une diffusion.
    #[test]
    fn converts_what_youtube_gives() {
        for name in ["fragments.m4a", "diffusion.ts"] {
            let tmp = tempfile::tempdir().unwrap();
            let to = tmp.path().join("son.mp3");
            let mut last = 0.0;
            to_mp3(&sample(name), &to, &mut |s| {
                last = s;
                true
            })
            .unwrap();
            let p = lofty::read_from_path(&to).unwrap().properties().clone();
            assert!((p.duration().as_secs_f64() - 3.0).abs() < 0.1 && (last - 3.0).abs() < 0.1, "{name} {p:?} {last}");
            assert!(p.audio_bitrate().is_some_and(|b| (190..=195).contains(&b)), "{name} {p:?}");
            assert_eq!((p.sample_rate(), p.channels()), (Some(44_100), Some(2)), "{name}");
        }
    }

    /// Un fichier coupé ou tordu donne une erreur, jamais une chute.
    #[test]
    fn broken_packets() {
        let whole = fs::read(sample("diffusion.ts")).unwrap();
        assert!(unwrap(&whole).is_some_and(|s| s.len() > 20_000 && s[0] == 0xFF));
        for cut in [0, 1, 187, 188, 376, 377, 1000, 5000] {
            let _ = unwrap(&whole[..cut]);
        }
        for i in 0..1500 {
            let mut bad = whole[..188 * 12].to_vec();
            bad[i] = !bad[i];
            let _ = unwrap(&bad);
        }
        assert_eq!(unwrap(&[0x47; 188 * 3]), None);
    }

    #[test]
    fn stops_and_refuses() {
        let tmp = tempfile::tempdir().unwrap();
        let to = tmp.path().join("son.mp3");
        assert_eq!(to_mp3(&sample("fragments.m4a"), &to, &mut |s| s < 1.0).unwrap_err().0, "Arrêté.");
        let bad = tmp.path().join("faux.m4a");
        std::fs::write(&bad, b"pas de la musique").unwrap();
        assert!(to_mp3(&bad, &to, &mut |_| true).unwrap_err().0.contains("convertir"));
    }
}
