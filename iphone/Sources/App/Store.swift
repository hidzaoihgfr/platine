import Foundation
import SwiftUI

/// Un petit message, le temps de le lire.
@MainActor
final class Notices: ObservableObject {
    struct Notice: Equatable, Identifiable {
        let id = UUID()
        let text: String
        let bad: Bool
    }
    @Published private(set) var now: Notice?

    func say(_ text: String, bad: Bool = false) {
        let n = Notice(text: text, bad: bad)
        now = n
        UIAccessibility.post(notification: .announcement, argument: text)
        Task {
            try? await Task.sleep(nanoseconds: bad ? 5_000_000_000 : 2_600_000_000)
            if now == n { now = nil }
        }
    }
    func close() { now = nil }
}

/// Retient le dernier résultat : refaire un long rangement à chaque battement de l'écran ralentirait tout.
final class Memo<Value> {
    private var last: (key: String, value: Value)?
    func callAsFunction(_ key: String, _ make: () -> Value) -> Value {
        if let last, last.key == key { return last.value }
        let v = make()
        last = (key, v)
        return v
    }
}

/// La bibliothèque vue d'ici : ce que le PC a dit, et ce qu'il ne sait pas encore.
@MainActor
final class Store: ObservableObject {
    @Published private(set) var index = Index() { didSet { revision += 1 } }
    /// Change avec la bibliothèque : dit quand refaire un long rangement.
    private(set) var revision = 0
    @Published private(set) var playlists: [Playlist] = []
    /// Les favoris, le dernier d'abord.
    @Published private(set) var liked: [Track] = []
    /// Faux tant que la bibliothèque n'a jamais été reçue.
    @Published private(set) var known = false
    /// La dernière fois que le PC a tout donné.
    @Published private(set) var synced: Date?
    /// Une version de Platine plus récente que celle-ci attend d'être installée.
    @Published private(set) var next: String?

    /// Une playlist créée loin du PC vient de recevoir son vrai numéro.
    var onRenumber: (Int, Int) -> Void = { _, _ in }
    var onChange: () -> Void = {}
    /// Les morceaux téléchargés que le PC ne montre plus : son disque est peut-être débranché.
    var extras: () -> [Track] = { [] }

    private let link: Link
    private let notices: Notices
    private var base = Library()
    private var there: Set<Int> = []
    private var changes: [Change]
    private var hearts: Set<Int> = []
    private var tag: String?
    private var edits = 0
    private var flushing: Task<Void, Error>?
    private var syncing = false

    init(link: Link, notices: Notices) {
        self.link = link
        self.notices = notices
        changes = Disk.read([Change].self, "changements.json") ?? []
    }

    /// Ce qui était là la dernière fois, sans attendre le PC.
    func open() async {
        let file = Disk.home.appendingPathComponent("bibliotheque.json")
        let l = await Task.detached { (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode(Library.self, from: $0) } }.value
        guard let l, !known else { return }
        base = l
        tag = UserDefaults.standard.string(forKey: "etiquette")
        synced = UserDefaults.standard.object(forKey: "synchro") as? Date
        known = true
        await rebuild()
    }

    /// Un autre PC : ses morceaux n'ont rien à voir avec ceux d'avant.
    func clear() {
        base = Library()
        changes = []
        tag = nil
        synced = nil
        known = false
        index = Index()
        for k in ["etiquette", "etiquette-web", "moment", "synchro"] { UserDefaults.standard.removeObject(forKey: k) }
        for f in ["bibliotheque.json", "changements.json"] { try? FileManager.default.removeItem(at: Disk.home.appendingPathComponent(f)) }
        overlay()
    }

    private func rebuild() async {
        let fresh = base.app.flatMap { newer($0, Link.version) ? $0 : nil }
        if next != fresh { next = fresh }
        let here = Set(base.tracks.map { $0.id })
        there = here
        let all = base.tracks + extras().filter { !here.contains($0.id) }
        index = await Task.detached(priority: .userInitiated) { Index(all) }.value
        overlay()
    }

    /// Favoris et playlists changent souvent, la bibliothèque rarement : eux seuls se recalculent à chaque geste.
    private func overlay() {
        let l = base.applying(changes)
        playlists = l.playlists
        let hearted = l.tracks.filter { $0.favorite != nil }.sorted { ($0.favorite!, $0.id) > ($1.favorite!, $1.id) }
        hearts = Set(hearted.map { $0.id })
        liked = hearted
        onChange()
    }

    // MARK: Lire

    /// Faux pour un morceau téléchargé que le PC ne montre plus.
    func fromPc(_ id: Int) -> Bool { there.contains(id) }
    func isLiked(_ id: Int) -> Bool { hearts.contains(id) }
    func tracks(_ ids: [Int]) -> [Track] { ids.compactMap { index.byId[$0] } }
    func ids(of kept: Kept) -> [Int] { index.tracks(of: kept, playlists: playlists, favorites: liked.map { $0.id }) }

    /// Envoie ce qui attend, puis demande au PC ce qui a changé. Loin de lui, lit ce qu'il a laissé en ligne.
    @discardableResult
    func sync() async -> Trouble? {
        guard !syncing else { return nil }
        syncing = true
        defer { syncing = false }
        do {
            if link.source == .web, link.state != .searching { try await readOnline() } else { try await readPc() }
            return nil
        } catch { return error as? Trouble }
    }

    private func readPc() async throws {
        try await flush()
        let before = edits
        let r = try await link.ask("GET", "/bibliotheque", headers: tag.map { ["If-None-Match": $0] } ?? [:])
        let moment = link.moment
        said()
        if r.response.statusCode == 200 {
            let data = r.data
            let l = try await Task.detached(priority: .userInitiated) { try JSONDecoder().decode(Library.self, from: data) }.value
            // Changée entre-temps d'ici : cette réponse ne dit déjà plus la vérité. La prochaine le fera.
            guard edits == before else { return }
            await take(l, data, tag: r.response.value(forHTTPHeaderField: "Etag"))
        }
        UserDefaults.standard.set(moment, forKey: "moment")
        await link.keepPass(base.web)
    }

    /// Ce que le PC a dit de vive voix depuis compte davantage : sa copie en ligne a parfois une minute de retard.
    private func readOnline() async throws {
        let d = UserDefaults.standard
        guard let r = try await link.onlineLibrary(d.string(forKey: "etiquette-web")) else { return said() }
        let l = try await Task.detached(priority: .userInitiated) { try JSONDecoder().decode(Library.self, from: r.data) }.value
        said()
        d.set(r.tag, forKey: "etiquette-web")
        guard let at = l.at, at > d.integer(forKey: "moment") else { return }
        d.set(at, forKey: "moment")
        await take(l, r.data, tag: nil)
    }

    private func said() {
        synced = Date()
        UserDefaults.standard.set(synced, forKey: "synchro")
    }

    private func take(_ l: Library, _ data: Data, tag: String?) async {
        base = l
        self.tag = tag
        UserDefaults.standard.set(tag, forKey: "etiquette")
        known = true
        try? data.write(to: Disk.home.appendingPathComponent("bibliotheque.json"), options: .atomic)
        await rebuild()
    }

    /// Demande au PC de relire ses dossiers, et attend qu'il ait fini.
    func refresh() async {
        do {
            try await link.order("rescan")
            for _ in 0..<60 {
                guard let s = try await link.order("scan_status") as? [String: Any], s["running"] as? Bool == true else { break }
                try await Task.sleep(nanoseconds: 500_000_000)
            }
            await sync()
        } catch { notices.say(error.localizedDescription, bad: true) }
    }

    // MARK: Changer

    private func edit(_ c: Change) {
        changes.append(c)
        edits += 1
        Disk.write(changes, "changements.json")
        overlay()
        // Loin du PC, inutile de le chercher à chaque geste : tout partira quand il reviendra.
        if link.state == .connected { Task { try? await flush() } }
    }

    /// Dit au PC ce qui a changé, dans l'ordre. Sans lui, cela attendra.
    private func flush() async throws {
        if let flushing { return try await flushing.value }
        guard !changes.isEmpty else { return }
        let job = Task {
            while let c = changes.first {
                var done = c
                do {
                    let (name, args) = c.order
                    let answer = try await link.order(name, args)
                    // Relié à un autre PC pendant ce temps : ces changements ne comptent plus.
                    guard changes.first == c else { return }
                    changes.removeFirst()
                    if case let .create(list, name, tracks, at) = c, let id = answer as? Int {
                        changes = changes.map { $0.renumbered(list, id) }
                        done = .create(list: id, name: name, tracks: tracks, at: at)
                        base = base.applying([done])
                        overlay()
                        onRenumber(list, id)
                        Disk.write(changes, "changements.json")
                        continue
                    }
                } catch let Trouble.said(why) {
                    guard changes.first == c else { return }
                    // Refusé : la playlist n'existe plus, par exemple. Insister ne servirait à rien.
                    changes.removeFirst()
                    Disk.write(changes, "changements.json")
                    overlay()
                    if case .played = c { continue }
                    notices.say(why, bad: true)
                    continue
                }
                base = base.applying([done])
                Disk.write(changes, "changements.json")
            }
        }
        flushing = job
        defer { flushing = nil }
        try await job.value
    }

    private var now: Int { Int(Date().timeIntervalSince1970 * 1000) }

    func like(_ id: Int, _ on: Bool) { edit(.favorite(track: id, on: on, at: now)) }
    func toggle(_ id: Int) { like(id, !isLiked(id)) }
    func countPlay(_ id: Int) { edit(.played(track: id, at: now)) }

    @discardableResult
    func create(_ name: String, _ tracks: [Int] = []) -> Int? {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return nil }
        let id = min(0, playlists.map { $0.id }.min() ?? 0) - 1
        edit(.create(list: id, name: name, tracks: tracks, at: now))
        return id
    }
    func rename(_ list: Int, _ name: String) {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if !name.isEmpty { edit(.rename(list: list, name: name)) }
    }
    func delete(_ list: Int) { edit(.delete(list: list)) }
    func fill(_ list: Int, _ tracks: [Int]) { edit(.fill(list: list, tracks: tracks)) }
    func add(_ tracks: [Int], to list: Playlist) {
        edit(.add(list: list.id, tracks: tracks))
        notices.say("Ajouté à « \(list.name) »")
    }
}
