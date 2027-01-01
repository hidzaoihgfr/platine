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

/// Le PC auquel cet iPhone est relié, et le chemin pour lui parler.
@MainActor
final class Link: ObservableObject {
    struct PC: Codable, Equatable {
        var id: String
        var name: String
        var hosts: [String]
        var port: Int
    }
    enum State { case searching, connected, away, stranger }

    @Published private(set) var pc: PC?
    @Published private(set) var state = State.searching
    /// La dernière fois que le PC a répondu.
    @Published private(set) var seen: Date?
    /// Appelé chaque fois que le PC est retrouvé.
    var onConnect: () -> Void = {}

    private var base: URL?
    private var key: Data?
    private let device: String
    /// De combien la montre du PC avance sur celle de l'iPhone.
    private var late: TimeInterval = 0
    private var search: Task<Bool, Never>?
    private let monitor = NWPathMonitor()

    private nonisolated static let session: URLSession = {
        let c = URLSessionConfiguration.ephemeral
        c.urlCache = nil
        c.requestCachePolicy = .reloadIgnoringLocalCacheData
        c.timeoutIntervalForRequest = 8
        return URLSession(configuration: c)
    }()

    init() {
        device = UserDefaults.standard.string(forKey: "appareil") ?? UUID().uuidString
        UserDefaults.standard.set(device, forKey: "appareil")
        key = Secrets.read()
        pc = key == nil ? nil : Disk.read(PC.self, "pc.json")
        // En rentrant à la maison, le Wi-Fi revient : le PC aussi.
        var first = true
        monitor.pathUpdateHandler = { [weak self] _ in
            if first { first = false; return }
            Task { @MainActor in await self?.find() }
        }
        monitor.start(queue: .main)
    }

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

    /// Toute la maison, soixante adresses à la fois.
    private nonisolated static func everywhere(_ port: Int, id: String?) async -> Found? {
        for mine in addresses() {
            let all = [mine] + neighbours(mine)
            for from in stride(from: 0, to: all.count, by: 64) {
                if let f = await first(Array(all[from..<min(from + 64, all.count)]), [port], id: id, wait: 1.5) { return f }
            }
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
    /// `near` : un coup d'œil discret, seulement là où il était.
    @discardableResult
    func find(near: Bool = false, joined: Bool = false) async -> Bool {
        if let search {
            let found = await search.value
            // Celle-ci avait commencé avant qu'on la demande : le PC est peut-être revenu depuis.
            return found || near || joined ? found : await find(joined: true)
        }
        let job = Task { () -> Bool in
            let found = await look(near: near)
            search = nil
            return found
        }
        search = job
        return await job.value
    }

    private func look(near: Bool) async -> Bool {
        guard let pc, key != nil, state != .stranger else { return false }
        // Sans Wi-Fi, il n'y a pas de maison où chercher.
        guard !Link.addresses().isEmpty else {
            base = nil
            state = .away
            return false
        }
        if !near, state != .connected { state = .searching }
        var found = await Link.first(pc.hosts, [pc.port], id: pc.id, wait: near ? 2 : 3)
        if !near {
            // Un autre programme lui a peut-être pris sa porte : il essaie alors les suivantes.
            if found == nil { found = await Link.first(pc.hosts, Array(4533...4542), id: pc.id, wait: 1.5) }
            // Ou la box lui a donné une autre adresse.
            if found == nil { found = await Link.everywhere(pc.port, id: pc.id) }
        }
        guard self.pc?.id == pc.id else { return false }
        guard let found else {
            base = nil
            state = .away
            return false
        }
        arrive(found)
        return true
    }

    private func arrive(_ f: Found) {
        let before = state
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
            if let i { found = await Link.first(i.hosts, [port], id: i.pc, wait: 3) }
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
        guard Secrets.write(k) else { throw Trouble.said("L’iPhone n’a pas pu garder la clé. Redémarre-le, puis recommence.") }
        key = k
        let hosts = [found.url.host ?? ""] + (i?.hosts ?? [])
        let p = PC(id: found.hello.platine, name: w.name, hosts: hosts.reduce(into: []) { if !$1.isEmpty && !$0.contains($1) { $0.append($1) } }, port: port)
        Disk.write(p, "pc.json")
        pc = p
        state = .searching
        arrive(found)
    }

    /// Oublie le PC. Ce qui est téléchargé reste.
    func forget() {
        Secrets.write(nil)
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

    // MARK: Parler au PC

    private func signed(_ method: String, _ path: String, _ body: Data) -> URL? {
        guard let base, let key, var c = URLComponents(url: base, resolvingAgainstBaseURL: false) else { return nil }
        let t = String(Int(Date().timeIntervalSince1970 + late))
        c.path = path
        c.queryItems = [.init(name: "a", value: device), .init(name: "t", value: t), .init(name: "s", value: Proof.sign(key, method, path, t, Proof.digest(body)))]
        return c.url
    }

    /// L'adresse d'un morceau ou d'une pochette. Elle reste bonne une journée.
    func address(_ path: String) -> URL? { signed("GET", path, Data()) }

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
            guard again, await find() else {
                state = .away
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
