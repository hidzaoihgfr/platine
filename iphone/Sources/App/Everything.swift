import SwiftUI

/// Où l'on est dans l'appli.
@MainActor
final class Nav: ObservableObject {
    enum Tab: String, CaseIterable {
        case music, search, downloads, pc
        var name: String { ["music": "Musique", "search": "Recherche", "downloads": "Téléchargés", "pc": "Connexion"][rawValue]! }
        var icon: String { ["music": "books.vertical", "search": "magnifyingglass", "downloads": "arrow.down.to.line", "pc": "desktopcomputer"][rawValue]! }
    }
    enum Page: Hashable {
        case album(String), artist(String), playlist(Int), favorites
    }
    /// Ce qu'on demande avant d'agir.
    enum Ask: Equatable {
        case create([Int]), rename(Int, String), delete(Int, String), drop(Kept, String), forget
    }
    @Published var tab = Tab.music
    @Published var paths: [Tab: [Page]] = [:]
    @Published var playerOpen = false
    @Published var queueOpen = false
    @Published var ask: Ask?
    /// Les morceaux pour lesquels on choisit une playlist.
    @Published var adding: [Int]?
    /// Un QR code lu par l'appareil photo de l'iPhone, hors de l'appli.
    @Published var invitation: Invitation?

    func go(_ p: Page) {
        withAnimation(.spring(response: 0.4, dampingFraction: 0.9)) { playerOpen = false }
        queueOpen = false
        if tab == .pc { tab = .music }
        if paths[tab]?.last != p { paths[tab, default: []].append(p) }
    }
    /// Toucher l'onglet où l'on est ramène à son début.
    func open(_ t: Tab) {
        if t == tab { paths[t] = [] }
        tab = t
    }
}

/// Tout ce qui vit pendant que l'appli est ouverte.
@MainActor
final class Everything {
    static let shared = Everything()
    let notices = Notices()
    let nav = Nav()
    let link: Link
    let store: Store
    let covers: Covers
    let downloads: Downloads
    let player: Player
    private var timer: Timer?
    private var ticks = 0

    private init() {
        #if DEBUG
        // Les essais repartent d'une appli toute neuve.
        if CommandLine.arguments.contains("--neuf") {
            Disk.erase()
            Secrets.write(nil, .pc)
            Secrets.write(nil, .web)
            for k in UserDefaults.standard.dictionaryRepresentation().keys { UserDefaults.standard.removeObject(forKey: k) }
        }
        // Ou d'une appli qui n'a encore rien écouté.
        if CommandLine.arguments.contains("--neuf") || CommandLine.arguments.contains("--relire") {
            Incoming.empty()
            try? FileManager.default.removeItem(at: Disk.home.appendingPathComponent("file.json"))
        }
        watchScreen()
        #endif
        link = Link()
        store = Store(link: link, notices: notices)
        covers = Covers(link: link)
        downloads = Downloads(link: link, store: store, covers: covers, notices: notices)
        player = Player(link: link, store: store, downloads: downloads, covers: covers, notices: notices)
        link.onConnect = { [unowned self] in
            Task {
                await store.sync()
                downloads.reroute()
            }
        }
        // Loin du PC, sa copie en ligne prend le relais.
        link.onLeave = { [unowned self] in
            guard link.source == .web else { return }
            Task {
                await store.sync()
                downloads.reroute()
                // Sa box lui a peut-être seulement donné une autre adresse : on le cherche mieux, une fois, sans rien faire attendre.
                if !link.searched { await link.find() }
            }
        }
        store.onChange = { [unowned self] in
            player.follow()
            downloads.tidy()
        }
        let renumber = store.onRenumber
        store.onRenumber = { [unowned self] old, new in
            renumber(old, new)
            for (t, p) in nav.paths { nav.paths[t] = p.map { $0 == .playlist(old) ? .playlist(new) : $0 } }
        }
    }

    private var opened = false
    func open() async {
        guard !opened else { return }
        opened = true
        await store.open()
        player.open()
        await downloads.open()
        await link.find()
    }

    /// Devant les yeux, la bibliothèque se tient à jour toute seule.
    func active(_ on: Bool) {
        timer?.invalidate()
        timer = nil
        guard on, opened, link.pc != nil else { return }
        ticks = 0
        Task { if link.state == .connected { await store.sync() } else { await link.find() } }
        timer = .scheduledTimer(withTimeInterval: 5, repeats: true) { _ in Task { @MainActor in await Everything.shared.look() } }
    }
    private func look() async {
        ticks += 1
        switch link.state {
        case .connected:
            if ticks % 4 == 0 { await store.sync() }
            if ticks % 12 == 0 { downloads.tidy() }
        // Un coup d'œil là où il était ne coûte rien. Chercher mieux, une fois par minute suffit, et moins encore si le web fait l'affaire.
        case .away:
            let web = link.source == .web
            if !web || ticks % 3 == 0 { await link.find(near: ticks % (web ? 60 : 12) != 0) }
            if ticks % 12 == 0, link.source == .web {
                await store.sync()
                downloads.tidy()
            }
        case .searching, .stranger: break
        }
    }

    /// Se relie à un PC, puis va chercher sa musique.
    func pair(code: String, with i: Invitation? = nil) async throws {
        let before = UserDefaults.standard.string(forKey: "dernier")
        try await link.pair(code: code, with: i)
        if let before, before != link.pc?.id {
            player.reset()
            downloads.clear()
            store.clear()
        }
        UserDefaults.standard.set(link.pc?.id, forKey: "dernier")
        nav.tab = .music
        active(true)
    }
}
