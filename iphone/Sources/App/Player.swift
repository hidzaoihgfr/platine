import AVFoundation
import Combine
import MediaPlayer
import OSLog
import UIKit

/// Ce que vit le lecteur, lisible dans le journal du système pendant les essais. L'appli installée n'écrit rien.
func trace(_ s: @autoclosure () -> String) {
    #if DEBUG
    let text = s()
    Logger(subsystem: "app.musique.iphone", category: "lecteur").notice("\(text, privacy: .public)")
    #endif
}

#if DEBUG
/// Pendant les essais : dit quand l'écran se bloque, et si c'est toute la machine qui s'est arrêtée.
func watchScreen() {
    DispatchQueue(label: "veille", qos: .userInteractive).async {
        while true {
            let slept = Date()
            Thread.sleep(forTimeInterval: 0.2)
            let late = Date().timeIntervalSince(slept) - 0.2
            if late > 0.5 { trace("machine arrêtée \(String(format: "%.1f", late)) s") }
            let asked = Date(), answered = DispatchSemaphore(value: 0)
            DispatchQueue.main.async { answered.signal() }
            guard answered.wait(timeout: .now() + 0.7) == .timedOut else { continue }
            trace("écran bloqué")
            answered.wait()
            trace("écran libre, après \(String(format: "%.1f", Date().timeIntervalSince(asked))) s")
        }
    }
}
#endif

/// L'heure dans le morceau, à part : elle change quatre fois par seconde, et seule la barre a besoin de la suivre.
@MainActor
final class PlayTime: ObservableObject {
    @Published var position = 0.0
    @Published var duration = 0.0
}

@MainActor
final class Player: NSObject, ObservableObject {
    @Published private(set) var queue = Queue() { didSet { if queue != oldValue { rememberSoon() } } }
    /// Le morceau en cours, même s'il vient de quitter la bibliothèque.
    @Published private(set) var current: Track?
    /// Ce que l'on veut : le son peut se faire attendre.
    @Published private(set) var playing = false
    /// Le son se fait attendre : Wi-Fi lent, ou PC qui se réveille.
    @Published private(set) var waiting = false
    let time = PlayTime()

    private let link: Link
    private let store: Store
    private let downloads: Downloads
    private let covers: Covers
    private let notices: Notices

    /// Le premier joue, le second attend derrière lui : les albums s'enchaînent sans blanc.
    private var deck = AVQueuePlayer()
    private struct Loaded {
        let key: Int
        let item: AVPlayerItem
        let watch: NSKeyValueObservation
    }
    private var loaded: [Loaded] = []
    private var preparing: Task<Void, Never>?
    /// Change à chaque nouveau départ : un morceau qui arrive trop tard se reconnaît à cela.
    private var turn = 0
    /// Où reprendre, tant que rien n'est chargé.
    private var resumeAt = 0.0
    /// Secondes vraiment écoutées du morceau en cours.
    private var heard = 0.0
    private var last = 0.0
    private var counted = false
    private var failures = 0
    /// Le morceau qui a déjà eu sa deuxième chance, et d'où il venait : passer du PC au web lui en donne une autre.
    private var retried: String?
    private var chance: String { "\(queue.now?.key ?? -1) \(link.source)" }
    private var savedAt = 0.0
    private var saving: Task<Void, Never>?
    private var watching: Task<Void, Never>?
    private var art: (name: String, image: UIImage)?
    private var watches: [NSKeyValueObservation] = []
    private var ticker: Any?
    private var cut = false
    /// On place l'aiguille au milieu d'un morceau : le silence est voulu.
    private var settling = false

    init(link: Link, store: Store, downloads: Downloads, covers: Covers, notices: Notices) {
        self.link = link
        self.store = store
        self.downloads = downloads
        self.covers = covers
        self.notices = notices
        super.init()
        wire()
        listen()
        obeyKeys()
    }

    /// Branche la platine.
    private func wire() {
        deck.actionAtItemEnd = .advance
        ticker = deck.addPeriodicTimeObserver(forInterval: CMTime(value: 1, timescale: 4), queue: .main) { [weak self] t in
            MainActor.assumeIsolated { self?.tick(t.seconds) }
        }
        watches = [deck.observe(\.timeControlStatus) { [weak self] _, _ in
            Task { @MainActor in self?.look() }
        }]
        // La musique continue écran verrouillé, et même avec le bouton « silence ».
        Player.sound.async { try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default, policy: .longFormAudio) }
    }

    /// iOS redémarre parfois tout son moteur de son. L'ancienne platine ne jouerait alors plus jamais : il en faut une neuve.
    private func rewire() {
        let (wanted, at) = (playing, time.position)
        stop()
        ticker.map(deck.removeTimeObserver)
        deck = AVQueuePlayer()
        wire()
        trace("platine neuve")
        if wanted, queue.now != nil { start(at: at) }
    }

    // MARK: Ce qui joue

    private func track(_ e: Entry?) -> Track? {
        guard let e else { return nil }
        return store.index.byId[e.id] ?? (current?.id == e.id ? current : nil)
    }

    private func load(_ key: Int, _ item: AVPlayerItem) {
        let watch = item.observe(\.status) { [weak self] item, _ in
            trace("état \(item.status.rawValue) \(item.error.map { String(describing: $0) } ?? "")")
            if item.status == .failed { Task { @MainActor in self?.broke(item) } }
        }
        // À la fin de la file de la platine, même si celui d'avant vient juste d'en sortir.
        deck.insert(item, after: nil)
        loaded.append(Loaded(key: key, item: item, watch: watch))
    }

    private func unload() {
        preparing?.cancel()
        loaded = []
        deck.pause()
        trace("platine arrêtée")
        deck.removeAllItems()
        trace("platine vidée")
    }

    /// Un nouveau morceau commence : tout repart de zéro.
    private func begin(_ t: Track, at: Double = 0) {
        current = t
        #if DEBUG
        // Un morceau relancé n'est pas un morceau de plus.
        if noted != queue.now?.key {
            noted = queue.now?.key
            history += "\(t.title)|\(Date().timeIntervalSince1970);"
        }
        #endif
        heard = 0
        last = at
        counted = false
        resumeAt = at
        time.duration = t.duration
        time.position = at
        tell()
        if let p = t.picture, art?.name != p {
            Task {
                guard let i = await covers.image(p, small: false), current?.picture == p else { return }
                art = (p, i)
                tell()
            }
        }
    }

    #if DEBUG
    /// Ce qui a joué depuis le dernier choix, et quand : sur un Mac débordé, le robot des essais ne verrait pas tout passer.
    @Published private(set) var history = ""
    private var noted: Int?
    #endif

    /// Joue le morceau en cours de la file.
    private func start(at: Double = 0) {
        guard let e = queue.now, let t = track(e) else { return stop() }
        turn += 1
        let mine = turn
        trace("départ \(mine) : \(t.title) (\(t.kind)) à \(Int(at)) s, déjà prêts \(loaded.count)")
        begin(t, at: at)
        playing = true
        wakeSound()
        // Le suivant, déjà prêt, prend la place aussitôt.
        if at == 0, loaded.count == 2, loaded[1].key == e.key, loaded[1].item.status != .failed {
            loaded.removeFirst()
            deck.advanceToNextItem()
            deck.play()
            prepareNext()
            return
        }
        unload()
        waiting = true
        watch()
        Task {
            do {
                let item = try await make(t)
                guard mine == turn else { return }
                trace("posé \(mine) : \(t.title)")
                load(e.key, item)
                if at > 0 {
                    settling = true
                    defer { settling = false }
                    await ready(item)
                    guard mine == turn else { return }
                    if item.status == .readyToPlay { await item.seek(to: CMTime(seconds: at, preferredTimescale: 600)) }
                    guard mine == turn else { return }
                }
                if playing { deck.play() }
                prepareNext()
            } catch {
                if mine == turn { await failed(t) }
            }
        }
    }

    /// Attend qu'un morceau soit prêt, ou perdu.
    private func ready(_ item: AVPlayerItem) async {
        for _ in 0..<600 where item.status == .unknown { try? await Task.sleep(nanoseconds: 25_000_000) }
    }

    /// Pose le suivant derrière celui qui joue. Si la file a changé, l'ancien suivant s'en va.
    private func prepareNext() {
        func following() -> Entry? { queue.next(auto: true).map { queue.entries[$0] } }
        if loaded.count == 2 {
            if loaded[1].key == following()?.key { return }
            deck.remove(loaded[1].item)
            loaded.removeLast()
        }
        preparing?.cancel()
        guard let first = loaded.first, let next = following(), let t = track(next) else { return }
        let mine = turn
        preparing = Task {
            // Le morceau en cours d'abord.
            await ready(first.item)
            guard !Task.isCancelled, let item = try? await make(t) else { return }
            guard !Task.isCancelled, mine == turn, loaded.count == 1, loaded[0].item === first.item, following()?.key == next.key else { return }
            trace("suivant posé : \(t.title)")
            load(next.key, item)
        }
    }

    /// Un morceau prêt à poser sur la platine : depuis l'iPhone s'il y est, depuis le PC sinon.
    private func make(_ t: Track) async throws -> AVPlayerItem {
        let item = AVPlayerItem(asset: try await asset(t))
        // Un peu d'avance : la musique continue si le Wi-Fi a un trou.
        item.preferredForwardBufferDuration = 90
        return item
    }

    private func asset(_ t: Track) async throws -> AVURLAsset {
        let vorbis = t.kind == "ogg" || t.kind == "oga"
        let near = Incoming.place(t)
        var file = downloads.file(t.id) ?? (FileManager.default.fileExists(atPath: near.path) ? near : nil)
        if file == nil {
            // Trop gros pour arriver d'un coup : un mix de plusieurs heures se lit au fil du Wi-Fi.
            if t.size > 120_000_000, !vorbis { return AVURLAsset(url: try await address(t)) }
            let incoming = try Incoming(t, from: try await address(t))
            if !vorbis { return Loader.asset(incoming, kind: t.kind) }
            // Le décodeur a besoin du fichier entier. Il est petit : il arrive vite.
            file = try await withTaskCancellationHandler { try await incoming.whole() } onCancel: { incoming.abandon() }
        }
        guard let file else { throw Trouble.away }
        // Un .ogg contient parfois de l'Opus, que l'iPhone lit tout seul.
        if vorbis, let wave = await Task.detached(priority: .userInitiated, operation: { VorbisWave(file) }).value { return Loader.asset(wave, kind: "wav") }
        return AVURLAsset(url: file)
    }

    private func address(_ t: Track) async throws -> URL {
        if link.pass != nil { await link.settle() }
        if let url = link.address(of: t) { return url }
        guard await link.find(), let url = link.address(of: t) else { throw Trouble.away }
        return url
    }

    // MARK: Les fins et les pannes

    private func ended(_ item: AVPlayerItem) {
        trace("fini : \(current?.title ?? "?"), \(loaded.first?.item === item ? "attendu" : "inattendu"), suivant prêt : \(loaded.count > 1)")
        guard loaded.first?.item === item else { return }
        countPlay(ended: true)
        guard let to = queue.next(auto: true) else { return finish() }
        queue.at = to
        loaded.removeFirst()
        // Posé trop tard, juste quand l'autre finissait : la platine ne l'a pas pris.
        guard let next = loaded.first, next.key == queue.now?.key, deck.items().contains(next.item), let t = track(queue.now) else { return start() }
        // La platine passe toute seule au suivant.
        begin(t)
        if playing { deck.play() }
        prepareNext()
    }

    /// La file est finie : elle se remet au début, et attend.
    private func finish() {
        turn += 1
        queue.at = queue.entries.isEmpty ? -1 : 0
        unload()
        playing = false
        waiting = false
        if let t = track(queue.now) { begin(t) }
        remember()
        trace("file finie")
    }

    private func stop() {
        turn += 1
        unload()
        playing = false
        waiting = false
        resumeAt = time.position
        if queue.now == nil { current = nil }
        tell()
        remember()
    }

    #if DEBUG
    /// Le réseau lâche au milieu du morceau, comme dans un tunnel.
    func cutShort() {
        trace("coupure, en lecture : \(playing)")
        loaded.first.map { broke($0.item) }
    }
    #endif

    private func broke(_ item: AVPlayerItem) {
        if loaded.first?.item === item, let t = current {
            Task { await failed(t) }
        } else if loaded.count == 2, loaded[1].item === item {
            // Il aura une autre chance quand son tour viendra.
            deck.remove(item)
            loaded.removeLast()
        }
    }

    private func failed(_ t: Track) async {
        let mine = turn
        // En pause, personne n'attend : rien ne doit se mettre à jouer tout seul. « Lecture » reprendra d'ici.
        guard playing else { return stop() }
        if !downloads.has(t.id) {
            let found = await link.recover()
            guard mine == turn else { return }
            guard playing else { return stop() }
            guard link.address(of: t) != nil else { return lost() }
            // La coupure était passagère, le PC a changé d'adresse, ou le web prend le relais. Une deuxième chance, au même endroit.
            if retried != chance {
                retried = chance
                // Ses étiquettes ont peut-être été corrigées sur le PC : il n'a plus la taille annoncée. Le PC relit ses dossiers, et l'iPhone l'apprend.
                if found { await store.refresh() }
                // Le nom du morceau en ligne a peut-être changé. Et le web dit ici pourquoi il refuse.
                let trouble = found ? nil : await store.sync()
                guard mine == turn else { return }
                guard playing else { return stop() }
                if case let .said(why)? = trouble { return lost(why) }
                return start(at: time.position)
            }
        }
        failures += 1
        let isLast = queue.at + 1 >= queue.entries.count
        // Un morceau abîmé se saute. Trois de suite : inutile de faire défiler toute la file.
        if failures >= 3 {
            notices.say("Trois morceaux de suite ne se lisent pas : la musique s’arrête.", bad: true)
        } else { notices.say("« \(t.title) » ne peut pas être lu.", bad: true) }
        if failures >= 3 || isLast || queue.loop == .one {
            failures = 0
            time.position = 0
            stop()
        } else if let to = queue.next(auto: false) {
            queue.at = to
            start()
        }
    }

    /// Téléchargé, ou écouté il y a peu et encore là.
    private func isHere(_ id: Int) -> Bool {
        downloads.has(id) || store.index.byId[id].map { FileManager.default.fileExists(atPath: Incoming.place($0).path) } ?? false
    }

    /// Ni le PC ni le web ne donnent ce morceau : on continue avec le suivant qui s'écoute, s'il y en a un dans la file.
    /// `why` : le web ne donne plus rien du tout, et l'a dit.
    private func lost(_ why: String? = nil) {
        let next = queue.entries.indices.first { i in
            guard i > queue.at, let t = track(queue.entries[i]) else { return false }
            return isHere(t.id) || (why == nil && link.address(of: t) != nil)
        }
        if let next {
            notices.say(why ?? "\(link.excuse) : on passe à ce qui s’écoute.", bad: true)
            queue.at = next
            start()
        } else {
            notices.say(why ?? "\(link.excuse).", bad: true)
            stop()
        }
    }

    /// Le son est-il là, ou se fait-il attendre ?
    private func look() {
        let wait = playing && deck.timeControlStatus == .waitingToPlayAtSpecifiedRate
        trace("son \(deck.timeControlStatus.rawValue) \(deck.reasonForWaitingToPlay?.rawValue ?? "") veut \(playing) posés \(loaded.count) sur \(deck.items().count)")
        if playing, deck.timeControlStatus == .paused, !loaded.isEmpty, !settling { nudge() }
        guard wait != waiting, !loaded.isEmpty else { return }
        waiting = wait
        tell()
        if wait { watch() }
    }

    /// Le son se fait attendre : rien ne doit rester muet longtemps.
    private func watch() {
        watching?.cancel()
        let mine = turn, t = current
        func stuck() -> Bool { !Task.isCancelled && mine == turn && waiting && playing && t?.id == current?.id }
        watching = Task {
            // iOS hésite parfois alors que le début du morceau est déjà là : on joue sans attendre.
            try? await Task.sleep(nanoseconds: 1_200_000_000)
            guard stuck(), let t else { return }
            if let i = deck.currentItem, i.status == .readyToPlay, !i.loadedTimeRanges.isEmpty {
                trace("sans attendre : \(t.title)")
                deck.playImmediately(atRate: 1)
            }
            // Le morceau est arrivé, mais le lecteur d'Apple ne démarre pas : on le lui redonne, depuis l'iPhone cette fois.
            try? await Task.sleep(nanoseconds: 2_300_000_000)
            guard stuck() else { return }
            if isHere(t.id), !isLocal(t), again(t) { return }
            try? await Task.sleep(nanoseconds: 4_500_000_000)
            guard stuck() else { return }
            trace("trop long : \(t.title), \(deck.reasonForWaitingToPlay?.rawValue ?? ""), tampon \(deck.currentItem?.loadedTimeRanges.count ?? -1), prêt \(deck.currentItem?.status.rawValue ?? -1)")
            if isLocal(t) {
                _ = again(t)
                return
            }
            // Le PC s'est endormi, a changé d'adresse, ou n'est plus là : le web prend alors le relais.
            let before = link.source
            let found = await link.recover()
            guard stuck() else { return }
            if found || (link.source == .web && before != .web) { return start(at: time.position) }
            // Loin de chez soi, un réseau lent a droit à plus de temps.
            if link.source == .web {
                try? await Task.sleep(nanoseconds: 20_000_000_000)
                guard stuck() else { return }
                return lost("Le réseau est trop lent.")
            }
            lost()
        }
    }

    /// Le morceau posé se lit depuis l'iPhone : ni le Wi-Fi ni le PC ne le font attendre.
    private func isLocal(_ t: Track) -> Bool {
        downloads.has(t.id) || (deck.currentItem?.asset as? AVURLAsset)?.url.isFileURL == true
    }

    /// Redonne le morceau au lecteur d'Apple, s'il ne l'a toujours pas ouvert. Une seule fois.
    private func again(_ t: Track) -> Bool {
        guard deck.currentItem?.status != .readyToPlay, retried != chance else { return false }
        retried = chance
        trace("redonné : \(t.title)")
        start(at: time.position)
        return true
    }

    /// La musique devrait jouer, et la platine est à l'arrêt : personne ne l'a demandé.
    private func nudge() {
        let mine = turn
        Task {
            try? await Task.sleep(nanoseconds: 500_000_000)
            guard mine == turn, playing, !settling, !loaded.isEmpty, deck.timeControlStatus == .paused else { return }
            trace("relancé : \(current?.title ?? "")")
            deck.play()
        }
    }

    private func tick(_ s: Double) {
        guard s.isFinite, let first = loaded.first, deck.currentItem === first.item else { return }
        let step = s - last
        last = s
        if step > 0 && step < 2 { heard += step }
        if heard > 1 { failures = 0 }
        if heard > 20 { retried = nil }
        time.position = s
        if time.duration <= 0, first.item.duration.seconds.isFinite { time.duration = first.item.duration.seconds }
        countPlay(ended: false)
        if abs(s - savedAt) > 5 { remember() }
    }

    /// Un morceau compte comme écouté à la moitié, ou après quatre minutes.
    private func countPlay(ended: Bool) {
        guard let t = current, !counted, heard >= 5, ended || heard >= min(240, (time.duration > 0 ? time.duration : .infinity) / 2) else { return }
        counted = true
        store.countPlay(t.id)
    }

    // MARK: Les boutons

    /// Joue une liste. `at` : le morceau choisi. Sans lui, le premier, ou un au hasard pendant le mélange.
    func play(_ ids: [Int], from source: Source, at: Int? = nil, shuffle: Bool? = nil) {
        guard !ids.isEmpty else { return }
        failures = 0
        #if DEBUG
        history = ""
        noted = nil
        #endif
        queue.fill(ids, start: at, source: source, shuffle: shuffle ?? (queue.order != nil))
        start()
    }

    func toggle() { playing ? pause() : resume() }

    func pause() {
        playing = false
        waiting = false
        deck.pause()
        tell()
        remember()
    }

    func resume() {
        guard queue.now != nil else { return }
        failures = 0
        if loaded.isEmpty || loaded[0].item.status == .failed { return start(at: resumeAt) }
        playing = true
        wakeSound()
        deck.play()
        tell()
    }

    func next() {
        failures = 0
        guard let to = queue.next(auto: false) else { return finish() }
        queue.at = to
        start()
    }

    /// Revient au début du morceau ; au tout début, passe au précédent.
    func previous() {
        guard let to = queue.previous else { return }
        failures = 0
        if time.position > 3 || to == queue.at { return seek(0) }
        queue.at = to
        start()
    }

    func jump(_ key: Int) {
        guard let at = queue.entries.firstIndex(where: { $0.key == key }) else { return }
        failures = 0
        queue.at = at
        start()
    }

    func seek(_ seconds: Double) {
        let to = max(0, min(seconds, max(0, time.duration - 0.2)))
        time.position = to
        last = to
        if loaded.isEmpty { resumeAt = to } else {
            deck.seek(to: CMTime(seconds: to, preferredTimescale: 600), toleranceBefore: CMTime(value: 1, timescale: 10), toleranceAfter: CMTime(value: 1, timescale: 10)) { [weak self] _ in
                Task { @MainActor in self?.tell() }
            }
        }
        tell()
        remember()
    }

    private func change(_ f: (inout Queue) -> Void) {
        f(&queue)
        prepareNext()
    }
    func toggleShuffle() { change { $0.setShuffle($0.order == nil) } }
    func cycleRepeat() { change { $0.loop = $0.loop == .off ? .all : $0.loop == .all ? .one : .off } }
    func remove(_ key: Int) { change { $0.remove(key) } }
    func move(from: Int, to: Int) { change { $0.move(from: from, to: to) } }
    func clear() { change { $0.clear() } }
    func enqueue(_ ids: [Int], _ place: Queue.Where) {
        let empty = queue.now == nil
        change { $0.insert(ids, place) }
        if empty, let t = track(queue.now) { begin(t) }
        notices.say(place == .next ? "À suivre juste après" : "Ajouté à la file d’attente")
    }

    // MARK: Le son de l'iPhone

    /// À part : iOS peut prendre son temps, et l'écran ne doit pas l'attendre.
    private nonisolated static let sound = DispatchQueue(label: "son", qos: .userInitiated)
    private func wakeSound() { Player.sound.async { try? AVAudioSession.sharedInstance().setActive(true) } }

    private func listen() {
        func on(_ name: Notification.Name, _ f: @escaping @MainActor (Notification) -> Void) {
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { n in MainActor.assumeIsolated { f(n) } }
        }
        on(.AVPlayerItemDidPlayToEndTime) { [weak self] n in (n.object as? AVPlayerItem).map { self?.ended($0) } }
        on(.AVPlayerItemFailedToPlayToEndTime) { [weak self] n in (n.object as? AVPlayerItem).map { self?.broke($0) } }
        // Un appel, une alarme, une autre appli : la musique se tait, et reprend si iOS le propose.
        on(AVAudioSession.interruptionNotification) { [weak self] n in
            guard let self, let type = (n.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt).flatMap(AVAudioSession.InterruptionType.init) else { return }
            if type == .began {
                cut = playing
                if playing { pause() }
            } else if cut {
                cut = false
                let options = AVAudioSession.InterruptionOptions(rawValue: n.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0)
                if options.contains(.shouldResume) { resume() }
            }
        }
        // Écouteurs débranchés : la musique ne doit pas sortir dans la pièce.
        on(AVAudioSession.routeChangeNotification) { [weak self] n in
            if n.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt == AVAudioSession.RouteChangeReason.oldDeviceUnavailable.rawValue, self?.playing == true { self?.pause() }
        }
        on(AVAudioSession.mediaServicesWereResetNotification) { [weak self] _ in self?.rewire() }
        #if DEBUG
        // Les essais ne peuvent pas provoquer cette panne : ils la racontent.
        CFNotificationCenterAddObserver(CFNotificationCenterGetDarwinNotifyCenter(), nil, { _, _, _, _, _ in
            DispatchQueue.main.async { NotificationCenter.default.post(name: AVAudioSession.mediaServicesWereResetNotification, object: nil) }
        }, "app.musique.iphone.panne" as CFString, nil, .deliverImmediately)
        CFNotificationCenterAddObserver(CFNotificationCenterGetDarwinNotifyCenter(), nil, { _, _, _, _, _ in
            Task { @MainActor in Everything.shared.player.cutShort() }
        }, "app.musique.iphone.coupure" as CFString, nil, .deliverImmediately)
        #endif
        on(UIApplication.didEnterBackgroundNotification) { [weak self] _ in self?.remember() }
    }

    /// Écran verrouillé, centre de contrôle, écouteurs, voiture.
    private func obeyKeys() {
        let c = MPRemoteCommandCenter.shared()
        func on(_ command: MPRemoteCommand, _ f: @escaping @MainActor (Player, MPRemoteCommandEvent) -> Void) {
            command.addTarget { [weak self] e in
                MainActor.assumeIsolated {
                    guard let self, self.queue.now != nil else { return .noActionableNowPlayingItem }
                    f(self, e)
                    return .success
                }
            }
        }
        on(c.playCommand) { p, _ in p.resume() }
        on(c.pauseCommand) { p, _ in p.pause() }
        on(c.stopCommand) { p, _ in p.pause() }
        on(c.togglePlayPauseCommand) { p, _ in p.toggle() }
        on(c.nextTrackCommand) { p, _ in p.next() }
        on(c.previousTrackCommand) { p, _ in p.previous() }
        on(c.changePlaybackPositionCommand) { p, e in (e as? MPChangePlaybackPositionCommandEvent).map { p.seek($0.positionTime) } }
    }

    private nonisolated static func artwork(_ i: UIImage) -> MPMediaItemArtwork { MPMediaItemArtwork(boundsSize: i.size) { _ in i } }

    /// Dit à iOS ce qui joue.
    private func tell() {
        guard let t = current else {
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            return
        }
        var i: [String: Any] = [
            MPMediaItemPropertyTitle: t.title,
            MPMediaItemPropertyArtist: artistName(t.artist),
            MPMediaItemPropertyAlbumTitle: t.album ?? "",
            MPMediaItemPropertyPlaybackDuration: time.duration,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: time.position,
            MPNowPlayingInfoPropertyPlaybackRate: playing && !waiting ? 1.0 : 0.0,
            MPNowPlayingInfoPropertyDefaultPlaybackRate: 1.0,
            MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
        ]
        if let art, art.name == t.picture { i[MPMediaItemPropertyArtwork] = Player.artwork(art.image) }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = i
    }

    // MARK: Se souvenir

    private func rememberSoon() {
        saving?.cancel()
        saving = Task {
            try? await Task.sleep(nanoseconds: 400_000_000)
            if !Task.isCancelled { Disk.write(queue.saved, "file.json") }
        }
    }
    private func remember() {
        savedAt = time.position
        UserDefaults.standard.set(time.position, forKey: "place")
    }

    /// La file telle qu'on l'avait laissée, en pause.
    func open() {
        guard queue.entries.isEmpty, store.known, let s = Disk.read(Queue.Saved.self, "file.json") else { return }
        queue = Queue(s) { store.index.byId[$0] != nil }
        guard let t = track(queue.now) else { return }
        let same = s.ids.indices.contains(s.at) && s.ids[s.at] == t.id
        begin(t, at: same ? UserDefaults.standard.double(forKey: "place") : 0)
    }

    /// La bibliothèque a changé.
    func follow() {
        guard store.known, !queue.entries.isEmpty else { return }
        if let t = track(queue.now), t != current { current = t }
        queue.keep { store.index.byId[$0] != nil }
        prepareNext()
    }

    /// Un autre PC : la file d'avant ne veut plus rien dire.
    func reset() {
        queue = Queue()
        stop()
        time.position = 0
    }
}
