import Foundation
#if canImport(CVorbis)
import CVorbis
#endif

/// Un fichier Ogg Vorbis, vu comme un fichier WAV : l'iPhone ne sait pas lire le premier, mais le second oui.
/// Rien n'est converti d'avance, et rien ne se perd : chaque bout demandé est décodé au vol.
final class VorbisWave {
    private static let head = 44
    private let file: OpaquePointer
    private let rate: Int
    private let channels: Int
    private let samples: Int
    /// Le prochain échantillon que le décodeur donnera.
    private var at = 0
    /// Octets d'un échantillon, toutes voies comprises.
    private var step: Int { channels * 2 }
    var size: Int { VorbisWave.head + samples * step }

    init?(_ url: URL) {
        var error: Int32 = 0
        guard let f = stb_vorbis_open_filename(url.path, &error, nil) else { return nil }
        let info = stb_vorbis_get_info(f)
        let n = Int(stb_vorbis_stream_length_in_samples(f))
        guard n > 0, n < Int(Int32.max), info.sample_rate > 0, info.channels > 0 else {
            stb_vorbis_close(f)
            return nil
        }
        file = f
        rate = Int(info.sample_rate)
        channels = min(2, Int(info.channels))
        samples = n
        _ = stb_vorbis_seek_start(f)
    }
    deinit { stb_vorbis_close(file) }

    private var header: Data {
        var d = Data()
        func text(_ s: String) { d.append(contentsOf: s.utf8) }
        func long(_ n: Int) { withUnsafeBytes(of: UInt32(clamping: n).littleEndian) { d.append(contentsOf: $0) } }
        func short(_ n: Int) { withUnsafeBytes(of: UInt16(clamping: n).littleEndian) { d.append(contentsOf: $0) } }
        text("RIFF"); long(size - 8); text("WAVEfmt "); long(16)
        short(1); short(channels); long(rate); long(rate * step); short(step); short(16)
        text("data"); long(size - VorbisWave.head)
        return d
    }

    /// Les octets du fichier WAV imaginaire, à partir de n'importe lequel.
    func read(from: Int, count: Int) -> Data {
        let end = min(size, from + count)
        guard from >= 0, from < end else { return Data() }
        var out = Data()
        if from < VorbisWave.head { out = header.subdata(in: from..<min(end, VorbisWave.head)) }
        let start = max(0, from - VorbisWave.head), stop = end - VorbisWave.head
        guard start < stop else { return out }
        let first = start / step, last = (stop + step - 1) / step
        let sound = decode(first, last)
        out.append(sound.subdata(in: (start - first * step)..<(stop - first * step)))
        return out
    }

    private func decode(_ first: Int, _ last: Int) -> Data {
        if at != first {
            _ = stb_vorbis_seek(file, UInt32(first))
            at = first
        }
        // Ce que le décodeur ne donne pas, à la toute fin d'un fichier abîmé, reste du silence.
        var out = Data(count: (last - first) * step)
        out.withUnsafeMutableBytes { raw in
            guard let p = raw.bindMemory(to: Int16.self).baseAddress else { return }
            while at < last {
                let n = Int(stb_vorbis_get_samples_short_interleaved(file, Int32(channels), p + (at - first) * channels, Int32((last - at) * channels)))
                if n <= 0 { at = -1; return }
                at += n
            }
        }
        return out
    }
}
