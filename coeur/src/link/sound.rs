//! Du son de YouTube (AAC, dans un fichier « .m4a ») à un MP3 que tout sait lire.
use crate::{error::Res, Error};
use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, MonoPcm, Quality};
use std::{
    fs::File,
    io::{BufWriter, Seek, SeekFrom, Write},
    mem::MaybeUninit,
    path::Path,
};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error as Bad,
    formats::{probe::Hint, TrackType},
    io::MediaSourceStream,
};

fn no(_: impl std::fmt::Debug) -> Error {
    "Ce son ne se laisse pas convertir.".into()
}

/// Convertit un morceau. YouTube le donne en 128 kbit/s : à 192, le MP3 n'y perd rien qui s'entende.
/// `step` reçoit les secondes déjà faites ; s'il rend faux, tout s'arrête.
pub fn to_mp3(from: &Path, to: &Path, step: &mut dyn FnMut(f64) -> bool) -> Res<()> {
    let source = MediaSourceStream::new(Box::new(File::open(from)?), Default::default());
    let mut file = symphonia::default::get_probe().probe(Hint::new().with_extension("m4a"), source, Default::default(), Default::default()).map_err(no)?;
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

    fn sample() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/liens/fragments.m4a")
    }

    /// Trois secondes, telles que YouTube les donne : coupées en morceaux.
    #[test]
    fn converts_what_youtube_gives() {
        let tmp = tempfile::tempdir().unwrap();
        let to = tmp.path().join("son.mp3");
        let mut last = 0.0;
        to_mp3(&sample(), &to, &mut |s| {
            last = s;
            true
        })
        .unwrap();
        let p = lofty::read_from_path(&to).unwrap().properties().clone();
        assert!((p.duration().as_secs_f64() - 3.0).abs() < 0.1 && (last - 3.0).abs() < 0.1, "{p:?} {last}");
        assert!(p.audio_bitrate().is_some_and(|b| (190..=195).contains(&b)), "{p:?}");
        assert_eq!((p.sample_rate(), p.channels()), (Some(44_100), Some(2)));
    }

    #[test]
    fn stops_and_refuses() {
        let tmp = tempfile::tempdir().unwrap();
        let to = tmp.path().join("son.mp3");
        assert_eq!(to_mp3(&sample(), &to, &mut |s| s < 1.0).unwrap_err().0, "Arrêté.");
        let bad = tmp.path().join("faux.m4a");
        std::fs::write(&bad, b"pas de la musique").unwrap();
        assert!(to_mp3(&bad, &to, &mut |_| true).unwrap_err().0.contains("convertir"));
    }
}
