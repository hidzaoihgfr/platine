import Foundation
import UIKit

/// Ce qui est gardé sur l'iPhone. On choisit un album ou une playlist ; les fichiers suivent tout seuls, même appli fermée.
@MainActor
final class Downloads: NSObject, ObservableObject {
    struct File: Codable {
        let track: Track
        let size: Int
        /// Pour quels albums ou playlists il est là. Plus aucun : il s'en va.
        var why: Set<Kept>
    }
    private struct Saved: Codable {
        var kept: [Kept]
        var files: [File]
    }

    /// Le dernier choisi d'abord.
    @Published private(set) var kept: [Kept] = []
    @Published private(set) var files: [Int: File] = [:]
    /// Ce qui est en route.
    @Published private(set) var coming: Set<Int> = []
    /// Télécharger aussi avec le forfait : seulement si on le demande.
    @Published var spends = UserDefaults.standard.bool(forKey: "forfait") {
        didSet {
            UserDefaults.standard.set(spends, forKey: "forfait")
            restart { _ in true }
        }
    }
    /// Ceux que l'on vient d'arrêter pour les reprendre autrement : leur fin ne veut rien dire.
    private var ignored: Set<Int> = []

    private let link: Link
    private let store: Store
    private let covers: Covers
    private let notices: Notices
    /// Ceux qui viennent d'échouer attendent un peu avant de recommencer.
    private var failed: [Int: Date] = [:]
    /// Donné par iOS quand il réveille l'appli pour des téléchargements finis.
    var wake: (() -> Void)?

    nonisolated static let name = "app.musique.iphone.telechargements"
    private nonisolated static let folder = Disk.folder("Morceaux")
    private lazy var session: URLSession = {
        let c = URLSessionConfiguration.background(withIdentifier: Downloads.name)
        c.isDiscretionary = false
        c.sessionSendsLaunchEvents = true
        // Chaque téléchargement dit s'il a le droit de passer par le forfait.
        c.allowsCellularAccess = true
        c.httpMaximumConnectionsPerHost = 3
        c.timeoutIntervalForResource = 20 * 3600
        return URLSession(configuration: c, delegate: self, delegateQueue: nil)
    }()

    init(link: Link, store: Store, covers: Covers, notices: Notices) {
        self.link = link
        self.store = store
        self.covers = covers
        self.notices = notices
        super.init()
        let s = Disk.read(Saved.self, "telecharges.json")
        kept = s?.kept ?? []
        // Un fichier effacé par ailleurs se retélécharge.
        for f in s?.files ?? [] where FileManager.default.fileExists(atPath: Downloads.place(f.track).path) { files[f.track.id] = f }
        store.extras = { [unowned self] in files.values.map { $0.track } }
        store.onRenumber = { [unowned self] old, new in
            kept = kept.map { $0 == .playlist(old) ? .playlist(new) : $0 }
            save()
        }
    }

    /// Retrouve ce qui était en route avant la fermeture de l'appli.
    func open() async {
        let tasks = await session.allTasks
        coming = Set(tasks.filter { $0.state == .running || $0.state == .suspended }.compactMap { $0.taskDescription.flatMap(Int.init) })
        tidy()
    }

    private nonisolated static func place(_ t: Track) -> URL { folder.appendingPathComponent("\(t.id).\(t.kind)") }
    func file(_ id: Int) -> URL? { files[id].map { Downloads.place($0.track) } }
    func has(_ id: Int) -> Bool { files[id] != nil }
    var size: Int { files.values.reduce(0) { $0 + $1.size } }

    // MARK: Choisir

    func isKept(_ k: Kept) -> Bool { kept.contains(k) }

    func keep(_ k: Kept) {
        guard !isKept(k) else { return }
        kept.insert(k, at: 0)
        failed = [:]
        tidy()
        if let w = waits { notices.say(w == .wifi ? "Le téléchargement attend le Wi-Fi. Pour te servir de ton forfait : onglet Téléchargés." : w == .pc ? "Le téléchargement commencera dès que ton PC répondra." : "Le téléchargement commencera dès que tu auras du réseau.") }
    }

    enum Wait { case pc, network, wifi }
    /// Ce qui manque pour télécharger, s'il manque quelque chose.
    var waits: Wait? {
        switch link.source {
        case .pc: return nil
        case .web: return link.cellular && !spends ? .wifi : nil
        case .none: return link.pass == nil ? .pc : .network
        }
    }
    func drop(_ k: Kept) {
        kept.removeAll { $0 == k }
        tidy()
    }
    func toggle(_ k: Kept) { isKept(k) ? drop(k) : keep(k) }

    /// Un autre PC : ses morceaux n'ont rien à voir avec ceux d'avant.
    func clear() {
        session.getAllTasks { $0.forEach { $0.cancel() } }
        for f in files.values { try? FileManager.default.removeItem(at: Downloads.place(f.track)) }
        kept = []
        files = [:]
        coming = []
        covers.keepOnly([])
        save()
    }

    /// Où en est un album ou une playlist.
    struct Progress: Equatable {
        var done = 0
        var total = 0
        var size = 0
        var isWhole: Bool { total > 0 && done == total }
    }
    func progress(_ k: Kept) -> Progress {
        let ids = Set(store.ids(of: k)).union(files.values.filter { $0.why.contains(k) }.map { $0.track.id })
        return ids.reduce(into: Progress(total: ids.count)) { p, id in
            if let f = files[id] {
                p.done += 1
                p.size += f.size
            }
        }
    }

    // MARK: Ranger

    private func save() { Disk.write(Saved(kept: kept, files: Array(files.values)), "telecharges.json") }

    /// Fait correspondre les fichiers à ce qui est choisi : ce qui manque arrive, ce qui ne sert plus s'en va.
    func tidy() {
        guard store.known else { return }
        // Une playlist supprimée n'a plus rien à garder.
        kept.removeAll { k in
            if case let .playlist(id) = k { return !store.playlists.contains { $0.id == id } }
            return false
        }
        var why: [Int: Set<Kept>] = [:]
        var order: [Int] = []
        for k in kept {
            for id in store.ids(of: k) where why[id, default: []].insert(k).inserted && why[id]!.count == 1 { order.append(id) }
        }
        let all = Set(kept)
        for (id, f) in files {
            // Disparu du PC, disque débranché peut-être : il reste tant que son album est choisi.
            let still = store.fromPc(id) ? why[id] ?? [] : f.why.intersection(all)
            if still.isEmpty {
                try? FileManager.default.removeItem(at: Downloads.place(f.track))
                files[id] = nil
            } else if still != f.why { files[id]!.why = still }
        }
        save()
        covers.keepOnly(Set(files.values.compactMap { $0.track.picture }))

        let unwanted = coming.subtracting(order)
        if !unwanted.isEmpty {
            coming.subtract(unwanted)
            session.getAllTasks { $0.filter { $0.taskDescription.flatMap(Int.init).map(unwanted.contains) ?? false }.forEach { $0.cancel() } }
        }
        // Le PC est peut-être là : inutile de commencer par internet.
        guard link.source != .none, link.state != .searching else { return }
        for id in order where files[id] == nil && !coming.contains(id) && (failed[id].map { $0 < Date() } ?? true) {
            guard let t = store.index.byId[id], store.fromPc(id), let url = link.address(of: t, lasts: 6 * 86_400) else { continue }
            var ask = URLRequest(url: url)
            ask.allowsCellularAccess = spends
            let task = session.downloadTask(with: ask)
            task.taskDescription = String(id)
            task.countOfBytesClientExpectsToReceive = Int64(t.size)
            coming.insert(id)
            task.resume()
        }
    }

    /// Le PC est revenu, ou vient de partir : ce qui est en route reprend par le bon chemin.
    func reroute() {
        guard link.source != .none else { return }
        let web = link.source == .web
        restart { ($0.originalRequest?.url?.query?.contains("X-Amz-") ?? false) != web }
    }

    private func restart(_ which: @escaping (URLSessionTask) -> Bool) {
        session.getAllTasks { all in
            let these = all.filter { which($0) }
            Task { @MainActor in
                for t in these {
                    self.ignored.insert(t.taskIdentifier)
                    if let id = t.taskDescription.flatMap(Int.init) { self.coming.remove(id) }
                    t.cancel()
                }
                self.tidy()
            }
        }
    }

    private func arrived(_ id: Int, _ fresh: URL) {
        guard let t = store.index.byId[id], kept.contains(where: { store.ids(of: $0).contains(id) }) else {
            try? FileManager.default.removeItem(at: fresh)
            return
        }
        let size = (try? fresh.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
        let to = Downloads.place(t)
        try? FileManager.default.removeItem(at: to)
        do { try FileManager.default.moveItem(at: fresh, to: to) } catch { return }
        files[id] = File(track: t, size: size, why: Set(kept.filter { store.ids(of: $0).contains(id) }))
        save()
        if let p = t.picture { Task { await covers.keep(p) } }
    }

    private func ended(_ id: Int, ok: Bool, task: Int) {
        if ignored.remove(task) != nil { return }
        coming.remove(id)
        if ok { failed[id] = nil } else { failed[id] = Date().addingTimeInterval(60) }
    }
}

extension Downloads: URLSessionDownloadDelegate {
    nonisolated func urlSession(_ s: URLSession, downloadTask t: URLSessionDownloadTask, didFinishDownloadingTo tmp: URL) {
        // iOS efface ce fichier dès la fin de cette fonction : il faut le mettre à l'abri tout de suite.
        guard let id = t.taskDescription.flatMap(Int.init), (t.response as? HTTPURLResponse)?.statusCode == 200 else { return }
        let safe = Downloads.folder.appendingPathComponent("\(id).neuf")
        try? FileManager.default.removeItem(at: safe)
        guard (try? FileManager.default.moveItem(at: tmp, to: safe)) != nil else { return }
        Task { @MainActor in arrived(id, safe) }
    }
    nonisolated func urlSession(_ s: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        guard let id = task.taskDescription.flatMap(Int.init) else { return }
        let ok = error == nil && (task.response as? HTTPURLResponse)?.statusCode == 200, number = task.taskIdentifier
        Task { @MainActor in ended(id, ok: ok, task: number) }
    }
    nonisolated func urlSessionDidFinishEvents(forBackgroundURLSession s: URLSession) {
        Task { @MainActor in
            wake?()
            wake = nil
        }
    }
}
