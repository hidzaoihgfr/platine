import AVFoundation

/// Donne au lecteur d'Apple un fichier Ogg Vorbis comme s'il était un WAV, au fur et à mesure qu'il le demande.
final class WaveLoader: NSObject, AVAssetResourceLoaderDelegate {
    private let wave: VorbisWave
    private let queue = DispatchQueue(label: "vorbis", qos: .userInitiated)
    /// Octets déjà donnés d'affilée : au-delà d'un peu d'avance, rien ne presse.
    private var given = 0

    private init(_ wave: VorbisWave) { self.wave = wave }

    private static var tie = 0
    /// Le morceau prêt à jouer. Rien si ce n'est pas du Vorbis.
    static func asset(_ file: URL) -> AVURLAsset? {
        guard let wave = VorbisWave(file), let url = URL(string: "platine-vorbis://son/\(file.deletingPathExtension().lastPathComponent).wav") else { return nil }
        let a = AVURLAsset(url: url), loader = WaveLoader(wave)
        a.resourceLoader.setDelegate(loader, queue: loader.queue)
        // L'attache vit aussi longtemps que le morceau : lui ne retient pas son délégué.
        objc_setAssociatedObject(a, &tie, loader, .OBJC_ASSOCIATION_RETAIN)
        return a
    }

    func resourceLoader(_ r: AVAssetResourceLoader, shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest) -> Bool {
        if let info = request.contentInformationRequest {
            info.contentType = AVFileType.wav.rawValue
            info.contentLength = Int64(wave.size)
            info.isByteRangeAccessSupported = true
        }
        given = 0
        feed(request)
        return true
    }

    /// Par petits bouts, en laissant respirer : le lecteur annule quand il en a assez.
    private func feed(_ request: AVAssetResourceLoadingRequest) {
        guard !request.isCancelled, !request.isFinished else { return }
        guard let d = request.dataRequest else { return request.finishLoading() }
        let end = d.requestsAllDataToEndOfResource ? wave.size : min(wave.size, Int(d.requestedOffset) + d.requestedLength)
        let at = Int(d.currentOffset)
        guard at < end else { return request.finishLoading() }
        let piece = wave.read(from: at, count: min(256 * 1024, end - at))
        d.respond(with: piece)
        given += piece.count
        queue.asyncAfter(deadline: .now() + (given > 24_000_000 ? 0.5 : given > 6_000_000 ? 0.03 : 0)) { [weak self] in self?.feed(request) }
    }
}
