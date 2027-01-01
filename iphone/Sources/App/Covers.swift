import CoreImage
import SwiftUI
import UIKit

/// Les pochettes : en mémoire, puis sur l'iPhone, puis sur le PC ou le web.
@MainActor
final class Covers: ObservableObject {
    private let link: Link
    private let memory = NSCache<NSString, UIImage>()
    private var coming: [String: Task<UIImage?, Never>] = [:]
    /// iOS peut vider ce dossier quand il manque de place…
    private nonisolated static let cache: URL = {
        let u = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("Pochettes", isDirectory: true)
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true)
        return u
    }()
    /// … mais pas celui-ci : les pochettes de ce qui est téléchargé.
    private nonisolated static let kept = Disk.folder("Pochettes")

    init(link: Link) {
        self.link = link
        memory.totalCostLimit = 120_000_000
    }

    /// Celle qui est déjà là, sans attendre.
    func ready(_ name: String, small: Bool) -> UIImage? { memory.object(forKey: file(name, small) as NSString) }

    private func file(_ name: String, _ small: Bool) -> String { small ? name + "-p" : name }

    func image(_ name: String, small: Bool) async -> UIImage? {
        let f = file(name, small)
        if let i = memory.object(forKey: f as NSString) { return i }
        if let job = coming[f] { return await job.value }
        let url = link.address(cover: f)
        let job = Task.detached(priority: .userInitiated) { () -> UIImage? in
            for dir in [Covers.kept, Covers.cache] {
                if let d = try? Data(contentsOf: dir.appendingPathComponent(f)), let i = UIImage(data: d) { return i.preparingForDisplay() ?? i }
            }
            guard let url, let d = await Covers.fetch(url), let i = UIImage(data: d) else { return nil }
            try? d.write(to: Covers.cache.appendingPathComponent(f), options: .atomic)
            return i.preparingForDisplay() ?? i
        }
        coming[f] = job
        let i = await job.value
        coming[f] = nil
        if let i { memory.setObject(i, forKey: f as NSString, cost: Int(i.size.width * i.size.height * i.scale * i.scale) * 4) }
        return i
    }

    private nonisolated static let painter = CIContext(options: [.cacheIntermediates: false])

    /// La pochette réduite à ses couleurs, pour éclairer le fond. Floutée une fois pour toutes : rien à recalculer en défilant.
    func glow(_ name: String) async -> UIImage? {
        let key = name + "-lueur" as NSString
        if let i = memory.object(forKey: key) { return i }
        guard let small = await image(name, small: true) else { return nil }
        let i = await Task.detached(priority: .userInitiated) { Covers.soften(small) }.value
        if let i { memory.setObject(i, forKey: key, cost: 70_000) }
        return i
    }

    nonisolated static func soften(_ i: UIImage) -> UIImage? {
        guard let c = CIImage(image: i) else { return nil }
        let soft = c.clampedToExtent()
            .applyingGaussianBlur(sigma: c.extent.width * 0.16)
            .applyingFilter("CIColorControls", parameters: [kCIInputSaturationKey: 1.35])
        return painter.createCGImage(soft, from: c.extent).map { UIImage(cgImage: $0) }
    }

    private nonisolated static let session: URLSession = {
        let c = URLSessionConfiguration.ephemeral
        c.urlCache = nil
        c.timeoutIntervalForRequest = 8
        c.httpMaximumConnectionsPerHost = 5
        return URLSession(configuration: c)
    }()
    private nonisolated static func fetch(_ url: URL) async -> Data? {
        guard let (d, r) = try? await session.data(from: url), (r as? HTTPURLResponse)?.statusCode == 200 else { return nil }
        return d
    }

    /// Met les deux tailles d'une pochette à l'abri, avec les morceaux téléchargés.
    func keep(_ name: String) async {
        for small in [true, false] {
            let f = file(name, small), from = Covers.cache.appendingPathComponent(f), to = Covers.kept.appendingPathComponent(f)
            if FileManager.default.fileExists(atPath: to.path) { continue }
            // Encore en mémoire, mais plus sur le disque : iOS a fait de la place. On la redemande.
            if !FileManager.default.fileExists(atPath: from.path) { memory.removeObject(forKey: f as NSString) }
            guard await image(name, small: small) != nil else { continue }
            try? FileManager.default.copyItem(at: from, to: to)
        }
    }
    /// Ne garde à l'abri que celles-ci.
    func keepOnly(_ names: Set<String>) {
        for f in (try? FileManager.default.contentsOfDirectory(atPath: Covers.kept.path)) ?? [] where !names.contains(f.replacingOccurrences(of: "-p", with: "")) {
            try? FileManager.default.removeItem(at: Covers.kept.appendingPathComponent(f))
        }
    }
}
