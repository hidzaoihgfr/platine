#if canImport(AVFoundation)
import AVFoundation
import XCTest
@testable import Platine

/// Combien de temps entre le doigt et le son, selon le format et la façon de faire. Seulement avec le serveur du PC à côté.
@MainActor
final class VitesseTests: XCTestCase {
    private var bench = ""
    private let id = UUID().uuidString
    private var key = Data()

    private func pc(_ name: String) async throws -> [String: Any] {
        var r = URLRequest(url: URL(string: "\(bench)/commande/\(name)")!)
        r.httpMethod = "POST"
        r.httpBody = Data("{}".utf8)
        let (d, _) = try await URLSession.shared.data(for: r)
        return (try JSONSerialization.jsonObject(with: d) as? [String: Any])?["ok"] as? [String: Any] ?? [:]
    }

    private func signed(_ port: Int, _ path: String) -> URL {
        let t = String(Int(Date().timeIntervalSince1970))
        return URL(string: "http://127.0.0.1:\(port)\(path)?a=\(id)&t=\(t)&s=\(Proof.sign(key, "GET", path, t, Proof.digest(Data())))&n=\(Int.random(in: 0..<1_000_000))")!
    }

    private func measure(_ name: String, _ kind: String, _ item: AVPlayerItem, waits: Bool = true) async {
        let p = AVPlayer(), start = Date()
        p.automaticallyWaitsToMinimizeStalling = waits
        p.replaceCurrentItem(with: item)
        p.play()
        var ready: Double?, playing: Double?, moving: Double?
        while moving == nil, Date().timeIntervalSince(start) < 9 {
            let now = Date().timeIntervalSince(start) * 1000
            if ready == nil, item.status != .unknown { ready = now }
            if playing == nil, p.timeControlStatus == .playing { playing = now }
            if p.currentTime().seconds > 0.05 { moving = now }
            try? await Task.sleep(nanoseconds: 4_000_000)
        }
        let ms = { (x: Double?) in x.map { "\(Int($0)) ms" } ?? "jamais" }
        print("VITESSE|\(name)|\(kind)|prêt \(ms(ready))|joue \(ms(playing))|avance \(ms(moving))")
        p.replaceCurrentItem(with: nil)
    }

    func testFromFingerToSound() async throws {
        guard let b = ProcessInfo.processInfo.environment["BANC"] else { throw XCTSkip("sans le serveur du PC") }
        bench = b
        try? AVAudioSession.sharedInstance().setCategory(.playback)
        _ = try? await pc("phone_invite")
        let phone = try await pc("phone")
        let link = try XCTUnwrap((phone["invitation"] as? [String: Any])?["link"] as? String)
        let invitation = try XCTUnwrap(Invitation(URL(string: link)!))
        let t = String(Int(Date().timeIntervalSince1970))
        var r = URLRequest(url: URL(string: "http://127.0.0.1:\(invitation.port)/relier")!)
        r.httpMethod = "POST"
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        r.httpBody = try JSONSerialization.data(withJSONObject: ["id": id, "name": "mesure", "time": Int(t)!, "proof": Proof.sign(Data(invitation.code.utf8), "relier", id, "mesure", t)])
        _ = try await URLSession.shared.data(for: r)
        key = Proof.key(invitation.code, id)
        let tracks = try JSONDecoder().decode(Library.self, from: try await URLSession.shared.data(from: signed(invitation.port, "/bibliotheque")).0).tracks

        for round in 1...2 {
            for kind in ["mp3", "flac", "opus", "wav"] {
                let all = tracks.filter { $0.kind == kind }
                guard let t = all.isEmpty ? nil : all[round % all.count] else { continue }
                let path = "/audio/\(t.id).\(kind)", direct = signed(invitation.port, path)
                let long = AVPlayerItem(url: direct)
                long.preferredForwardBufferDuration = 90
                await measure("comme l'appli", kind, long)
                let t0 = Date()
                let incoming = try Incoming(t, from: signed(invitation.port, path))
                await measure("d'un coup, dès les premiers octets", kind, AVPlayerItem(asset: Loader.asset(incoming, kind: kind)))
                let whole = try await incoming.whole()
                print("VITESSE|arrivé en entier|\(kind)|\(Int(Date().timeIntervalSince(t0) * 1000)) ms|\(t.size) octets")
                XCTAssertEqual(try Data(contentsOf: whole).count, t.size)
                await measure("sans avance demandée", kind, AVPlayerItem(url: signed(invitation.port, path)))
                await measure("sans attendre", kind, AVPlayerItem(url: signed(invitation.port, path)), waits: false)
                await measure("durée exacte", kind, AVPlayerItem(asset: AVURLAsset(url: signed(invitation.port, path), options: [AVURLAssetPreferPreciseDurationAndTimingKey: true])))
                await measure("autre serveur", kind, AVPlayerItem(url: URL(string: "\(bench)/musique/audio/\(t.id)?n=\(Int.random(in: 0..<1_000_000))")!))
                let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(round)-\(t.id).\(kind)")
                try await URLSession.shared.data(from: signed(invitation.port, path)).0.write(to: file)
                await measure("fichier sur l'iPhone", kind, AVPlayerItem(url: file))
                if round == 1 { await measure("par le témoin", kind, AVPlayerItem(url: signed(4600, path))) }
            }
        }
    }
}
#endif
