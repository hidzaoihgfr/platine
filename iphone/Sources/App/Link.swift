import Foundation
import Network
import UIKit

enum Trouble: LocalizedError, Equatable {
    /// Le PC ne répond pas.
    case away
    /// L'iPhone n'a pas le droit de parler au réseau de la maison.
    case forbidden
    /// Le PC ne connaît plus cet iPhone.
    case stranger
    /// Le PC dit non, et explique pourquoi.
    case said(String)

    var errorDescription: String? {
        switch self {
        case .away: return "Ton PC ne répond pas. Est-il allumé, avec Platine ouvert, sur le même Wi-Fi ?"
        case .forbidden: return "L’iPhone n’a pas le droit de parler à ton PC. Autorise « Réseau local » pour Platine, dans Réglages."
        case .stranger: return "Ton PC ne connaît plus cet iPhone. Scanne un nouveau code."
        case let .said(why): return why
        }
    }
}

/// Le PC auquel cet iPhone est relié, et le chemin pour lui parler. Loin de lui, la copie qu'il tient en ligne.
@MainActor
final class Link: ObservableObject {
    struct PC: Codable, Equatable {
        var id: String
        var name: String
        var hosts: [String]
        var port: Int
        /// Le nom sous lequel ce PC connaît cet iPhone : perdu, il faudrait se relier de nouveau.
        var device: String? = nil
    }
    enum State { case searching, connected, away, stranger }
    enum Source { case pc, web, none }

    @Published private(set) var pc: PC?
    @Published private(set) var state = State.searching
    /// De quoi lire la copie en ligne, si le PC en tient une.
    @Published private(set) var pass: Pass?
    /// Faux sans aucun réseau.
    @Published private(set) var online = true
    /// Vrai quand internet vient du forfait.
    @Published private(set) var cellular = false
    /// La dernière fois que le PC a répondu.
    @Published private(set) var seen: Date?
    /// Appelé chaque fois que le PC est retrouvé.
    var onConnect: () -> Void = {}
    /// Appelé quand on l'a cherché, et qu'il n'est pas là.
    var onLeave: () -> Void = {}

    private var base: URL?
    private var key: Data?
    private let device: String
    /// De combien la montre du PC avance sur celle de l'iPhone.
    private var late: TimeInterval = 0
    /// La même chose, pour celle de l'hébergeur.
    private var webLate: TimeInterval = 0
    private var search: Task<Bool, Never>?
    /// Vrai dès qu'on l'a cherché une première fois.
    private var looked = false
    /// Vrai si on l'a déjà cherché partout depuis qu'il est parti.
    private(set) var searched = false
    private let monitor = NWPathMonitor()

    /// La version de cette appli. Le PC la retient, pour savoir s'il en existe une plus récente.
    nonisolated static let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""

    private nonisolated static let session: URLSession = {
        let c = URLSessionConfiguration.ephemeral
        c.urlCache = nil
        c.requestCachePolicy = .reloadIgnoringLocalCacheData
        c.timeoutIntervalForRequest = 8
        return URLSession(configuration: c)
    }()

    init() {
        var saved = Disk.read(PC.self, "pc.json")
        device = saved?.device ?? UserDefaults.standard.string(forKey: "appareil") ?? UUID().uuidString
        UserDefaults.standard.set(device, forKey: "appareil")
        if saved != nil, saved?.device == nil {
            saved?.device = device
            Disk.write(saved, "pc.json")
        }
        key = Secrets.read(.pc)
        pc = key == nil ? nil : saved
        pass = pc == nil ? nil : Secrets.read(.web).flatMap { try? JSONDecoder().decode(Pass.self, from: $0) }
        // En rentrant à la maison, le Wi-Fi revient : le PC aussi.
        var first = true
        monitor.pathUpdateHandler = { [weak self] path in
            let news = !first
            first = false
            let (online, cellular) = (path.status == .satisfied, path.usesInterfaceType(.cellular))
            Task { @MainActor in
                guard let self else { return }
                let back = online && !self.online
                if self.online != online { self.online = online }
                if self.cellular != cellular { self.cellular = cellular }
                // Le réseau revient, mais pas le PC : la copie en ligne est de nouveau là.
                if news, await !self.find(), back { self.onLeave() }
            }
        }
        monitor.start(queue: .main)
    }

    // MARK: D'où vient la musique

    /// Le PC s'il est là, sa copie en ligne sinon.
    var source: Source { state == .connected ? .pc : pass != nil && online && state != .stranger ? .web : .none }

    /// Vrai si ce morceau peut s'écouter sans être sur l'iPhone.
    func reaches(_ t: Track) -> Bool { source == .pc || state == .searching || (source == .web && t.web != nil) }

    /// L'adresse d'un morceau. Sur le web, elle reste bonne `lasts` secondes ; sur le PC, une journée.
    func address(of t: Track, lasts: Int = 26 * 3600) -> URL? {
        switch source {
        case .pc: return signed("GET", "/audio/\(t.id).\(t.kind)", Data())
        case .web: return t.web.flatMap { web($0, lasts) }
        case .none: return nil
        }
    }

    /// L'adresse d'une pochette : « empreinte », ou « empreinte-p » pour la petite.
    func address(cover name: String) -> URL? {
        switch source {
        case .pc: return signed("GET", "/pochette/\(name)", Data())
        case .web: return web("pochettes/\(name).jpg", 3600)
        case .none: return nil
        }
    }

    /// Pourquoi un morceau ne vient ni du PC, ni du web.
    var excuse: String {
        if state == .stranger { return "Ton PC ne connaît plus cet iPhone" }
        if pass == nil { return "Ton PC ne répond plus" }
        return online ? "Ce morceau n’est pas en ligne, et ton PC ne répond pas" : "Pas de réseau"
    }

    /// Il ne répond plus : est-ce passager ? S'il a une copie en ligne, un coup d'œil suffit, et elle prend le relais. Sinon, on le cherche partout.
    func recover() async -> Bool { await find(near: pass != nil && online) }

    /// À l'ouverture, chez soi, le PC répond tout de suite : on lui laisse un instant avant de passer par internet.
    func settle() async {
        for _ in 0..<12 where !looked { try? await Task.sleep(nanoseconds: 100_000_000) }
    }

    /// L'heure du PC, en millisecondes.
    var moment: Int { Int((Date().timeIntervalSince1970 + late) * 1000) }

    // MARK: Trouver le PC

    private struct Hello: Decodable {
        let platine: String
        let name: String
        let time: Double
    }
    private typealias Found = (url: URL, hello: Hello)

    private nonisolated static func greet(_ host: String, _ port: Int, wait: TimeInterval) async throws -> Found {
        guard let url = URL(string: "http://\(host):\(port)") else { throw Trouble.away }
        let (data, _) = try await session.data(for: URLRequest(url: url, timeoutInterval: wait))
        return (url, try JSONDecoder().decode(Hello.self, from: data))
    }

    /// Le premier qui répond, et qui est bien le bon.
    private nonisolated static func first(_ hosts: [String], _ ports: [Int], id: String?, wait: TimeInterval) async -> Found? {
        await withTaskGroup(of: Found?.self) { group in
            for h in hosts { for p in ports { group.addTask { try? await greet(h, p, wait: wait) } } }
            for await r in group {
                if let r, id == nil || r.hello.platine == id {
                    group.cancelAll()
                    return r
                }
            }
            return nil
        }
    }

    /// Toute la maison. On frappe partout, et on ne parle qu'à ceux qui ouvrent.
    private nonisolated static func everywhere(_ port: Int, id: String?) async -> Found? {
        for mine in addresses() {
            let open = await Task.detached(priority: .userInitiated) { whoAnswers([mine] + neighbours(mine), port, wait: 1) }.value
            if let f = await first(open, [port], id: id, wait: 5) { return f }
        }
        return nil
    }

    /// Les adresses de cet iPhone chez soi : le Wi-Fi, ou le partage de connexion.
    private nonisolated static func addresses() -> [String] {
        var out: [String] = []
        var list: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&list) == 0 else { return [] }
        defer { freeifaddrs(list) }
        var next = list
        while let i = next?.pointee {
            next = i.ifa_next
            guard let a = i.ifa_addr, a.pointee.sa_family == UInt8(AF_INET), i.ifa_flags & UInt32(IFF_UP) != 0 else { continue }
            let name = String(cString: i.ifa_name)
            guard name.hasPrefix("en") || name.hasPrefix("bridge") else { continue }
            var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            if getnameinfo(a, socklen_t(a.pointee.sa_len), &host, socklen_t(host.count), nil, 0, NI_NUMERICHOST) == 0 { out.append(String(cString: host)) }
        }
        return out.filter { !$0.hasPrefix("169.254.") }
    }

    /// Cherche le PC là où il était, puis dans toute la maison. Une seule recherche à la fois.
    /// `near` : un coup d'œil discret, seulement là où il était. `wide` : partout, même ailleurs que chez soi.
    @discardableResult
    func find(near: Bool = false, wide: Bool = false, joined: Bool = false) async -> Bool {
        if let search {
            let found = await search.value
            // Celle-ci avait commencé avant qu'on la demande : le PC est peut-être revenu depuis.
            return found || near || joined ? found : await find(wide: wide, joined: true)
        }
        let job = Task { () -> Bool in
            let found = await look(near: near, wide: wide)
            looked = true
            search = nil
            return found
        }
        search = job
        return await job.value
    }

    private func leave() {
        let before = state
        base = nil
        state = .away
        if before != .away { onLeave() }
    }

    private func look(near: Bool, wide: Bool) async -> Bool {
        guard let pc, key != nil, state != .stranger else { return false }
        let mine = Link.addresses()
        // Sans Wi-Fi, il n'y a pas de maison où chercher.
        guard !mine.isEmpty else {
            leave()
            return false
        }
        if !near {
            searched = true
            if state != .connected { state = .searching }
        }
        var found = await Link.first(pc.hosts, [pc.port], id: pc.id, wait: near ? 2 : 3)
        if !near {
            // Un autre programme lui a peut-être pris sa porte : il essaie alors les suivantes.
            if found == nil { found = await Link.first(pc.hosts, Array(4533...4542), id: pc.id, wait: 2) }
            // Ou la box lui a donné une autre adresse. Chez quelqu'un d'autre, on ne frappe pas à toutes les portes.
            if found == nil, wide || mine.contains(where: { m in pc.hosts.contains { sameHome($0, m) } }) { found = await Link.everywhere(pc.port, id: pc.id) }
        }
        guard self.pc?.id == pc.id else { return false }
        guard let found else {
            leave()
            return false
        }
        arrive(found)
        return true
    }

    private func arrive(_ f: Found) {
        let before = state
        searched = false
        base = f.url
        late = f.hello.time - Date().timeIntervalSince1970
        seen = Date()
        if var p = pc, let host = f.url.host {
            p.hosts = [host] + p.hosts.filter { $0 != host }.prefix(5)
            p.port = f.url.port ?? p.port
            p.name = f.hello.name
            if p != pc {
                pc = p
                Disk.write(p, "pc.json")
            }
        }
        state = .connected
        if before != .connected { onConnect() }
    }

    // MARK: Se relier

    /// Se relie au PC qui montre ce code. Sans QR code, on ne sait que le code : le PC se cherche dans toute la maison.
    func pair(code: String, with i: Invitation? = nil) async throws {
        let port = i?.port ?? 4533
        // La première fois, iOS demande la permission de parler au réseau : on insiste le temps qu'elle arrive.
        let end = Date().addingTimeInterval(25)
        var found: Found?
        repeat {
            if let i { found = await Link.first(i.hosts, [port], id: i.pc, wait: 4) }
            if found == nil { found = await Link.everywhere(port, id: i?.pc) }
            if found == nil { try await Task.sleep(nanoseconds: 800_000_000) }
        } while found == nil && Date() < end
        guard let found else { throw await forbidden(i?.hosts.first ?? Link.addresses().first, port) ? Trouble.forbidden : .away }

        let time = Int(found.hello.time), name = UIDevice.current.name
        let body = try JSONSerialization.data(withJSONObject: ["id": device, "name": name, "time": time, "proof": Proof.sign(Data(code.utf8), "relier", device, name, String(time))])
        var r = URLRequest(url: found.url.appendingPathComponent("relier"))
        r.httpMethod = "POST"
        r.httpBody = body
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let (data, response) = try await Link.session.data(for: r)
        struct Welcome: Decodable { let name: String; let proof: String }
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw Trouble.said(Link.reason(data) ?? "Ce code n’est plus valable. Demande un nouveau code sur le PC.") }
        let w = try JSONDecoder().decode(Welcome.self, from: data)
        // Le PC prouve à son tour qu'il connaît le code.
        guard w.proof == Proof.sign(Data(code.utf8), "pc", device) else { throw Trouble.said("Ce n’est pas ton PC qui a répondu.") }

        let k = Proof.key(code, device)
        forgetPass()
        guard Secrets.write(k, .pc) else { throw Trouble.said("L’iPhone n’a pas pu garder la clé. Redémarre-le, puis recommence.") }
        key = k
        let hosts = [found.url.host ?? ""] + (i?.hosts ?? [])
        let p = PC(id: found.hello.platine, name: w.name, hosts: hosts.reduce(into: []) { if !$1.isEmpty && !$0.contains($1) { $0.append($1) } }, port: port, device: device)
        Disk.write(p, "pc.json")
        pc = p
        state = .searching
        arrive(found)
    }

    /// Oublie le PC. Ce qui est téléchargé reste.
    func forget() {
        Secrets.write(nil, .pc)
        forgetPass()
        try? FileManager.default.removeItem(at: Disk.home.appendingPathComponent("pc.json"))
        key = nil
        base = nil
        pc = nil
        seen = nil
        state = .searching
    }

    private nonisolated func forbidden(_ host: String?, _ port: Int) async -> Bool {
        guard let host else { return false }
        do {
            _ = try await Link.greet(host, port, wait: 2)
            return false
        } catch {
            return String(describing: (error as NSError).userInfo).localizedCaseInsensitiveContains("local network prohibited")
        }
    }

    // MARK: La copie en ligne

    private func web(_ name: String, _ lasts: Int) -> URL? { pass?.address(name, at: Date().addingTimeInterval(webLate), lasts: lasts, Proof.sums) }

    private func forgetPass() {
        Secrets.write(nil, .web)
        pass = nil
    }

    /// Le PC dit s'il tient une copie en ligne, et sous quelle marque. Si cet iPhone n'a pas la bonne clé, il la demande.
    func keepPass(_ tag: String?) async {
        guard state == .connected, tag != pass?.tag else { return }
        forgetPass()
        guard tag != nil, let key, let r = try? await ask("GET", "/web"), let sealed = ((try? JSONSerialization.jsonObject(with: r.data)) as? [String: Any])?["sealed"] as? String,
              let text = Proof.unhide(sealed, key), let p = try? JSONDecoder().decode(Pass.self, from: text) else { return }
        Secrets.write(text, .web)
        pass = p
    }

    /// La bibliothèque que le PC a laissée en ligne. Rien, si elle n'a pas changé depuis `tag`.
    func onlineLibrary(_ tag: String?, again: Bool = true) async throws -> (data: Data, tag: String?)? {
        guard source == .web, let url = web("bibliotheque", 600) else { throw Trouble.away }
        var r = URLRequest(url: url)
        if let tag { r.setValue(tag, forHTTPHeaderField: "If-None-Match") }
        let data: Data, answer: URLResponse
        do { (data, answer) = try await Link.session.data(for: r) } catch { throw Trouble.away }
        guard let response = answer as? HTTPURLResponse else { throw Trouble.away }
        switch response.statusCode {
        case 200:
            let text = try (data as NSData).decompressed(using: .zlib) as Data
            return (text, response.value(forHTTPHeaderField: "Etag"))
        case 304: return nil
        default:
            // Une montre fausse ferait refuser toutes les signatures : celle de l'hébergeur fait foi.
            if again, let t = response.value(forHTTPHeaderField: "Date").flatMap(readDate), abs(t.timeIntervalSinceNow - webLate) > 120 {
                webLate = t.timeIntervalSinceNow
                return try await onlineLibrary(tag, again: false)
            }
            let full = String(decoding: data.prefix(4000), as: UTF8.self).contains("cap exceeded")
            throw Trouble.said(full ? "La limite gratuite du jour est atteinte sur le web. Elle repart demain." : "Ta musique en ligne ne s’ouvre plus. Ouvre Platine près de ton PC pour la retrouver.")
        }
    }

    // MARK: Parler au PC

    private func signed(_ method: String, _ path: String, _ body: Data) -> URL? {
        guard let base, let key, var c = URLComponents(url: base, resolvingAgainstBaseURL: false) else { return nil }
        let t = String(Int(Date().timeIntervalSince1970 + late))
        c.path = path
        c.queryItems = [.init(name: "a", value: device), .init(name: "t", value: t), .init(name: "s", value: Proof.sign(key, method, path, t, Proof.digest(body)))]
        return c.url
    }

    private nonisolated static func reason(_ data: Data) -> String? {
        ((try? JSONSerialization.jsonObject(with: data)) as? [String: Any])?["error"] as? String
    }

    /// Une demande signée. Si le PC a changé d'adresse ou si les montres ne sont plus d'accord, elle se répare et recommence, une fois.
    func ask(_ method: String, _ path: String, body: Data = Data(), headers: [String: String] = [:], again: Bool = true) async throws -> (data: Data, response: HTTPURLResponse) {
        if state == .stranger { throw Trouble.stranger }
        if base == nil {
            guard await find() else { throw Trouble.away }
        }
        guard let url = signed(method, path, body) else { throw Trouble.away }
        var r = URLRequest(url: url)
        r.httpMethod = method
        r.setValue(Link.version, forHTTPHeaderField: "Platine")
        if !body.isEmpty {
            r.httpBody = body
            r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        for (k, v) in headers { r.setValue(v, forHTTPHeaderField: k) }
        let data: Data, answer: URLResponse
        do {
            (data, answer) = try await Link.session.data(for: r)
        } catch {
            if Task.isCancelled { throw error }
            base = nil
            guard again, await recover() else {
                leave()
                throw Trouble.away
            }
            return try await ask(method, path, body: body, headers: headers, again: false)
        }
        guard let response = answer as? HTTPURLResponse else { throw Trouble.away }
        seen = Date()
        switch response.statusCode {
        case 200..<300, 304:
            return (data, response)
        case 401:
            let why = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
            if why?["error"] as? String == "heure", again, let time = why?["time"] as? Double {
                late = time - Date().timeIntervalSince1970
                return try await ask(method, path, body: body, headers: headers, again: false)
            }
            state = .stranger
            forgetPass()
            throw Trouble.stranger
        default:
            throw Trouble.said(Link.reason(data) ?? "Ton PC a répondu quelque chose d’inattendu.")
        }
    }

    /// Un ordre, par son nom. Rend ce que le PC répond.
    @discardableResult
    func order(_ name: String, _ args: [String: Any] = [:]) async throws -> Any? {
        let body = try JSONSerialization.data(withJSONObject: args)
        let r = try await ask("POST", "/commande/\(name)", body: body)
        return ((try? JSONSerialization.jsonObject(with: r.data)) as? [String: Any])?["ok"]
    }
}
