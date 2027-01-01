import AVFoundation
import UniformTypeIdentifiers

/// D'où viennent les octets d'un morceau que le lecteur d'Apple ne sait pas aller chercher tout seul, ou pas assez vite.
protocol Bytes: AnyObject {
    var size: Int { get }
    /// Ce que c'est, dans les mots d'Apple.
    var type: String { get }
    /// Au plus `count` octets. Rien : pas encore arrivés.
    func take(from: Int, count: Int) throws -> Data?
    /// Plus personne n'écoute.
    func abandon()
}
extension Bytes { func abandon() {} }

extension VorbisWave: Bytes {
    var type: String { AVFileType.wav.rawValue }
    func take(from: Int, count: Int) -> Data? { read(from: from, count: count) }
}

/// Donne un morceau au lecteur d'Apple, au fur et à mesure qu'il le demande.
final class Loader: NSObject, AVAssetResourceLoaderDelegate {
    private let source: Bytes
    private let queue = DispatchQueue(label: "octets", qos: .userInitiated)

    private init(_ source: Bytes) { self.source = source }
    deinit { source.abandon() }

    private static var tie = 0
    static func asset(_ source: Bytes, kind: String) -> AVURLAsset {
        let a = AVURLAsset(url: URL(string: "platine-octets://morceau/\(UUID().uuidString).\(kind)")!), loader = Loader(source)
        a.resourceLoader.setDelegate(loader, queue: loader.queue)
        // L'attache vit aussi longtemps que le morceau : lui ne retient pas son délégué.
        objc_setAssociatedObject(a, &tie, loader, .OBJC_ASSOCIATION_RETAIN)
        return a
    }

    func resourceLoader(_ r: AVAssetResourceLoader, shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest) -> Bool {
        if let info = request.contentInformationRequest {
            info.contentType = source.type
            info.contentLength = Int64(source.size)
            info.isByteRangeAccessSupported = true
        }
        trace("demande \(source.type) : \(request.contentInformationRequest == nil ? "" : "nature, ")\(request.dataRequest.map { "\($0.requestedOffset) + \($0.requestedLength)\($0.requestsAllDataToEndOfResource ? ", jusqu'au bout" : "")" } ?? "rien") sur \(source.size)")
        feed(request, given: 0)
        return true
    }

    /// Par petits bouts, en laissant respirer : le lecteur annule quand il en a assez.
    private func feed(_ request: AVAssetResourceLoadingRequest, given: Int) {
        guard !request.isCancelled, !request.isFinished else { return }
        guard let d = request.dataRequest else { return request.finishLoading() }
        let end = d.requestsAllDataToEndOfResource ? source.size : min(source.size, Int(d.requestedOffset) + d.requestedLength)
        let at = Int(d.currentOffset)
        guard at < end else { return request.finishLoading() }
        do {
            guard let piece = try source.take(from: at, count: min(256 * 1024, end - at)), !piece.isEmpty else {
                // Le PC n'a pas encore envoyé jusque-là.
                return queue.asyncAfter(deadline: .now() + 0.015) { [weak self] in self?.feed(request, given: given) }
            }
            d.respond(with: piece)
            let given = given + piece.count
            // Une heure de musique décodée ne tiendrait pas en mémoire : passé un peu d'avance, rien ne presse.
            queue.asyncAfter(deadline: .now() + (given > 24_000_000 ? 0.5 : given > 6_000_000 ? 0.03 : 0)) { [weak self] in self?.feed(request, given: given) }
        } catch { request.finishLoading(with: error) }
    }
}

/// Un morceau qui arrive du PC. Il se joue dès ses premiers octets, et se range en entier sur l'iPhone :
/// une fois là, un trou dans le Wi-Fi ou un PC qui s'endort ne coupe plus la musique.
final class Incoming: NSObject, Bytes, URLSessionDataDelegate {
    let size: Int
    let type: String
    private let place: URL
    private let part: URL
    private let lock = NSLock()
    private var here = 0
    private var trouble: Error?
    private var done = false
    private var write: FileHandle?
    private var read: FileHandle?
    private var session: URLSession?

    private static let folder: URL = {
        let u = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("Ecoute", isDirectory: true)
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true)
        return u
    }()

    /// Là où le morceau se range, une fois entier.
    static func place(_ t: Track) -> URL { folder.appendingPathComponent("\(t.id)-\(t.size).\(t.kind)") }

    #if DEBUG
    /// Pour les essais : tout doit revenir du PC.
    static func empty() {
        for f in (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? [] { try? FileManager.default.removeItem(at: f) }
    }
    #endif

    /// Les derniers écoutés restent à portée. Les plus anciens laissent la place.
    private static func tidy() {
        let keys: Set<URLResourceKey> = [.contentModificationDateKey, .fileSizeKey]
        let all = ((try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: Array(keys))) ?? [])
            .compactMap { u in (try? u.resourceValues(forKeys: keys)).map { (u, $0.contentModificationDate ?? .distantPast, $0.fileSize ?? 0) } }
            .sorted { $0.1 > $1.1 }
        var total = 0
        for (u, _, size) in all {
            total += size
            if total > 400_000_000 { try? FileManager.default.removeItem(at: u) }
        }
    }

    init(_ t: Track, from url: URL) throws {
        Incoming.tidy()
        size = t.size
        type = UTType(filenameExtension: t.kind)?.identifier ?? UTType.audio.identifier
        place = Incoming.place(t)
        part = Incoming.folder.appendingPathComponent(UUID().uuidString + ".part")
        FileManager.default.createFile(atPath: part.path, contents: nil)
        write = try FileHandle(forWritingTo: part)
        read = try FileHandle(forReadingFrom: part)
        super.init()
        let c = URLSessionConfiguration.ephemeral
        c.urlCache = nil
        c.timeoutIntervalForRequest = 10
        session = URLSession(configuration: c, delegate: self, delegateQueue: nil)
        session?.dataTask(with: url).resume()
        // La session retient son délégué ; une fois sa seule tâche finie, elle le lâche.
        session?.finishTasksAndInvalidate()
    }

    /// Passé au suivant avant la fin : inutile de finir de le recevoir.
    func abandon() {
        if !lock.withLock({ done }) { session?.invalidateAndCancel() }
    }

    func take(from: Int, count: Int) throws -> Data? {
        try lock.withLock {
            let n = min(count, here - from)
            if n <= 0 {
                if let trouble { throw trouble }
                return nil
            }
            try read?.seek(toOffset: UInt64(from))
            return try read?.read(upToCount: n)
        }
    }

    /// Attend le morceau entier, et dit où il est.
    func whole() async throws -> URL {
        while true {
            let (ok, bad) = lock.withLock { (done, trouble) }
            if let bad { throw bad }
            if ok { return place }
            try await Task.sleep(nanoseconds: 15_000_000)
        }
    }

    func urlSession(_ s: URLSession, dataTask: URLSessionDataTask, didReceive r: URLResponse, completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        let ok = (r as? HTTPURLResponse)?.statusCode == 200
        if !ok { lock.withLock { trouble = Trouble.said("Le PC n’a pas envoyé ce morceau.") } }
        completionHandler(ok ? .allow : .cancel)
    }

    func urlSession(_ s: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        lock.withLock {
            do {
                try write?.write(contentsOf: data)
                here += data.count
            } catch { trouble = error }
        }
    }

    func urlSession(_ s: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        lock.withLock {
            try? write?.close()
            write = nil
            if trouble == nil, let error { trouble = error }
            if trouble == nil, here != size { trouble = Trouble.said("Ce morceau est arrivé incomplet.") }
            guard trouble == nil else {
                try? FileManager.default.removeItem(at: part)
                return
            }
            // Le fichier change de nom, mais reste ouvert pour qui le lit.
            try? FileManager.default.removeItem(at: place)
            do { try FileManager.default.moveItem(at: part, to: place) } catch { trouble = error }
            done = trouble == nil
            trace("arrivé : \(size) octets, \(trouble.map { String(describing: $0) } ?? "entier")")
        }
    }
}
