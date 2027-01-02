import XCTest
@testable import Platine

private var n = 0
private func track(_ title: String? = nil, artist: String = "", album: String? = nil, albumArtist: String? = nil, track: Int? = nil, disc: Int? = nil, year: Int? = nil, picture: String? = nil, plays: Int = 0) -> Track {
    n += 1
    return Track(id: n, title: title ?? "t\(n)", artist: artist, album: album, albumArtist: albumArtist, albumKey: album?.lowercased() ?? "", track: track, disc: disc, year: year, duration: 60, picture: picture, added: n, favorite: nil, plays: plays, played: nil, kind: "mp3", size: 1000)
}

/// Écrire les durées et les nombres.
final class FormatTests: XCTestCase {
    func testDurations() {
        XCTAssertEqual([0, 5, 65, 3600, 3727.9, .nan, .infinity, -1].map(clock), ["0:00", "0:05", "1:05", "1:00:00", "1:02:07", "–:––", "–:––", "–:––"])
        XCTAssertEqual([length(0), length(61)], ["–:––", "1:01"])
        XCTAssertEqual([10, 60, 1860, 3600, 7500].map(total), ["moins d’une minute", "1 min", "31 min", "1 h 00", "2 h 05"])
    }
    func testNumbers() {
        XCTAssertEqual([count(0, "titre"), count(1, "titre"), count(2, "titre"), count(2, "album gardé", "albums gardés")], ["0 titre", "1 titre", "2 titres", "2 albums gardés"])
        XCTAssertEqual(count(1204, "titre").filter { $0.isNumber }, "1204")
        XCTAssertEqual([0, 900_000, 74_200_000, 1_240_000_000, 2_000_000_000].map(weight), ["0 Mo", "moins d’1 Mo", "74 Mo", "1,2 Go", "2 Go"])
    }
    func testAgo() {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "Europe/Paris")!
        let at = { (day: Int, hour: Int, minute: Int) in c.date(from: DateComponents(year: 2027, month: 1, day: day, hour: hour, minute: minute))! }
        let now = at(5, 10, 30)
        XCTAssertEqual([now, at(5, 10, 18), at(5, 7, 20), at(4, 23, 50)].map { ago($0, now: now, calendar: c) }, ["à l’instant", "il y a 12 min", "il y a 3 h", "hier"])
        XCTAssertTrue(ago(at(3, 9, 0), now: now, calendar: c).contains("janvier"))
    }
}

/// Les mêmes règles que sur le PC : `src/lib/lib.test.ts`.
final class LibraryTests: XCTestCase {
    func testPerformers() {
        let cases = ["Daft Punk": ["Daft Punk"], "Un; Deux": ["Un", "Deux"], "Un feat. Deux": ["Un", "Deux"], "Un (ft. Deux)": ["Un", "Deux"], "Simon & Garfunkel": ["Simon & Garfunkel"], "Tyler, The Creator": ["Tyler, The Creator"], "Craft Spells": ["Craft Spells"], "P!nk (live)": ["P!nk (live)"], "": []]
        for (artist, names) in cases { XCTAssertEqual(performers(artist), names, artist) }
        XCTAssertEqual([artistName("Un; Deux"), artistName(""), artistName("Un;")], ["Un, Deux", "Artiste inconnu", "Un"])
    }

    func testAlbumsAndArtists() throws {
        let i = Index([
            track("B", artist: "Nora Velin", album: "Marée", track: 2, year: 2021, picture: "p"),
            track("A", artist: "Nora Velin feat. Milo", album: "Marée", track: 1),
            track("C", artist: "Nora Velin", album: "Marée", track: 1, disc: 2),
            track("D", artist: "Milo", album: "Mélange", albumArtist: "Various Artists"),
            track("E", artist: "nora vélin"),
            track("F"),
        ])
        let maree = try XCTUnwrap(i.albumByKey["marée"])
        XCTAssertEqual(maree.tracks.map { $0.title }, ["A", "B", "C"])
        XCTAssertEqual(maree.artist, "Nora Velin")
        XCTAssertEqual([maree.year, Int(maree.duration)], [2021, 180])
        XCTAssertEqual(maree.picture, "p")
        XCTAssertEqual([i.albumByKey["mélange"]!.artist, i.albumByKey["mélange"]!.artistKey], ["Artistes variés", ""])
        XCTAssertEqual(i.artists.map { $0.name }, ["Milo", "Nora Velin", "Artiste inconnu"])
        // Accents et majuscules ne font pas deux artistes ; un invité retrouve le morceau sur sa page.
        XCTAssertEqual(i.artistByKey["nora velin"]!.tracks.map { $0.title }.sorted(), ["A", "B", "C", "E"])
        XCTAssertEqual(i.artistByKey["milo"]!.tracks.map { $0.title }.sorted(), ["A", "D"])
        XCTAssertEqual(i.albums.map { $0.title }, ["Mélange", "Marée"], "le dernier arrivé d'abord")
        XCTAssertEqual(Index([track(artist: "Un", album: "Été"), track(artist: "Deux", album: "Été")]).albums[0].artist, "Artistes variés")
    }

    func testSearch() {
        let i = Index([track("L’été indien", artist: "Joe"), track("Indien", artist: "Été"), track("Œuvre", artist: "X", album: "Zèbre")])
        let found = { (q: String) in i.search(q).tracks.map { $0.title } }
        XCTAssertEqual(found("ete indien"), ["Indien", "L’été indien"])
        XCTAssertEqual(found("indien").first, "Indien")
        XCTAssertEqual(found("l'ete"), ["L’été indien"])
        XCTAssertEqual(found("oeuvre"), ["Œuvre"])
        XCTAssertEqual(found("  "), [])
        XCTAssertEqual(found("rien du tout"), [])
        XCTAssertEqual(i.search("zebre").albums.count, 1)
        XCTAssertEqual(i.search("joe").artists.first?.name, "Joe")
    }

    func testOrder() {
        let list = [track("10", artist: "B", plays: 3), track("9", artist: "A"), track("Été", artist: "A", plays: 9), track("« Aube »", artist: "C")]
        let t = { (how: TrackSort) in Index.sort(list, how).map { $0.title } }
        XCTAssertEqual(t(.title), ["9", "10", "« Aube »", "Été"])
        XCTAssertEqual(t(.recent), ["« Aube »", "Été", "9", "10"])
        XCTAssertEqual(t(.plays), ["Été", "10", "9", "« Aube »"])
        XCTAssertEqual(t(.artist), ["9", "Été", "10", "« Aube »"])
    }

    func testAnyNameSorts() {
        // Un tri qui se contredit ferait planter l'appli : des noms tordus, dans tous les ordres.
        let names = ["", "!", "…", "a", "A", "à", "1", "01", "10", "2", "日本", "Ω", "œ", "oe", "🎵", "a b", "ab", "«", "-"]
        for k in 0..<60 {
            let list = names.indices.map { track(names[($0 * 7 + k) % names.count], artist: names[($0 * 5 + k) % names.count]) }
            for how in TrackSort.allCases { XCTAssertEqual(Index.sort(list, how).count, names.count) }
            XCTAssertFalse(Index(list).artists.isEmpty)
        }
    }

    func testLargeLibrary() {
        let list = (0..<12_000).map { k in track("Titre \(k)", artist: "Artiste \(k % 900)\(k % 11 == 0 ? " feat. Artiste \(k % 7)" : "")", album: "Album \(k / 11)", track: k % 11) }
        let start = Date()
        let i = Index(list)
        let built = Date()
        XCTAssertEqual([i.albums.count, i.artists.count], [1091, 900])
        XCTAssertGreaterThan(i.search("titre 77").tracks.count, 100)
        print("MESURE|12 000 titres rangés en \(Int(built.timeIntervalSince(start) * 1000)) ms, cherchés en \(Int(Date().timeIntervalSince(built) * 1000)) ms")
    }
}

final class QueueTests: XCTestCase {
    private let from = Source(kind: .library, name: "Titres")
    private func start(_ list: [Int], _ at: Int? = 0, shuffle: Bool = false) -> Queue {
        var q = Queue()
        q.fill(list, start: at, source: from, shuffle: shuffle) { 0 }
        return q
    }
    private func ids(_ q: Queue) -> [Int] { q.entries.map { $0.id } }

    func testGoesOnAndStops() {
        var q = start([1, 2, 3], 1)
        XCTAssertEqual([q.at, q.next(auto: true), q.previous], [1, 2, 0])
        q.at = 2
        XCTAssertNil(q.next(auto: true))
        q.loop = .all
        XCTAssertEqual(q.next(auto: true), 0)
        q.loop = .one
        XCTAssertEqual([q.next(auto: true), q.next(auto: false)], [2, 0])
        q.at = 0
        XCTAssertEqual(q.previous, 0)
        q.loop = .all
        XCTAssertEqual(q.previous, 2)
        XCTAssertNil(Queue().next(auto: true))
        XCTAssertNil(Queue().previous)
        XCTAssertEqual(start([], nil).at, -1)
    }

    func testShuffleKeepsTheChosenOne() {
        var q = start([1, 2, 3, 4, 5], 2, shuffle: true)
        XCTAssertEqual(ids(q).first, 3)
        XCTAssertEqual(ids(q).sorted(), [1, 2, 3, 4, 5])
        q.at = 1
        let playing = q.now!.id
        q.setShuffle(false)
        XCTAssertEqual(ids(q), [1, 2, 3, 4, 5])
        XCTAssertEqual(q.now!.id, playing)
        q.at = 3
        q.setShuffle(true) { 0 }
        XCTAssertEqual([q.now!.id, q.at], [4, 0])
        let before = q
        q.setShuffle(true)
        XCTAssertEqual(q, before)
    }

    func testAddRemoveMove() {
        var q = start([1, 2, 3], 1)
        q.insert([8, 9], .next)
        q.insert([7], .end)
        XCTAssertEqual(ids(q), [1, 2, 8, 9, 3, 7])
        q.remove(q.entries[0].key)
        XCTAssertEqual(ids(q) + [q.at], [2, 8, 9, 3, 7, 0])
        q.remove(q.entries[0].key)
        XCTAssertEqual(ids(q).count, 5, "celui en cours ne se retire pas")
        q.move(from: 4, to: 1)
        XCTAssertEqual(ids(q) + [q.at], [2, 7, 8, 9, 3, 0])
        q.move(from: 0, to: 2)
        XCTAssertEqual(ids(q) + [q.at], [7, 8, 2, 9, 3, 2])
        XCTAssertEqual(q.upcoming.map { $0.id }, [9, 3])
        q.clear()
        XCTAssertEqual(ids(q) + [q.at], [2, 0])
        var empty = Queue()
        empty.insert([4], .next)
        XCTAssertEqual(empty.at, 0)
    }

    func testAddingWhileShuffled() {
        var q = start([1, 2, 3], 1, shuffle: true)
        q.insert([9], .next)
        XCTAssertEqual(Array(ids(q).prefix(2)), [2, 9])
        q.setShuffle(false)
        XCTAssertEqual(ids(q), [1, 2, 9, 3])
    }

    func testTheSameTrackTwice() {
        var q = start([1, 1, 1], 1)
        q.remove(q.entries[2].key)
        XCTAssertEqual(ids(q) + [q.at], [1, 1, 1])
    }

    func testComesBack() throws {
        var q = start([1, 2, 3, 4], 2, shuffle: true)
        q.at = 2
        q.loop = .all
        let again = Queue(try JSONDecoder().decode(Queue.Saved.self, from: JSONEncoder().encode(q.saved)), exists: { _ in true })
        XCTAssertEqual(ids(again), ids(q))
        XCTAssertEqual(again.at, 2)
        XCTAssertEqual(again.order!.map { $0.id }, [1, 2, 3, 4])
        XCTAssertEqual(again.source, from)
        XCTAssertEqual(again.loop, .all)
        // Le morceau en cours a disparu : on reprend au suivant.
        let gone = Queue(.init(ids: [1, 2, 3], at: 1, order: nil, source: from, loop: .off), exists: { $0 != 2 })
        XCTAssertEqual(ids(gone) + [gone.at], [1, 3, 1])
        XCTAssertEqual(Queue(.init(ids: [1, 2], at: 1, order: nil, source: from, loop: .one), exists: { _ in false }).at, -1)
        let odd = Queue(.init(ids: [1, 2], at: 9, order: [0, 0], source: nil, loop: .off), exists: { _ in true })
        XCTAssertEqual(odd.at, 0)
        XCTAssertNil(odd.order)
    }

    func testForgetsWhatIsGone() {
        var q = start([1, 2, 3], 1)
        q.keep { $0 == 3 }
        XCTAssertEqual(ids(q) + [q.at], [2, 3, 0])
    }
}

final class ChangesTests: XCTestCase {
    func testSeenBeforeThePcKnows() {
        let a = track("A"), b = track("B")
        let base = Library(tracks: [a, b], playlists: [Playlist(id: 5, name: "Du soir", created: 1, tracks: [a.id])])
        let l = base.applying([.favorite(track: a.id, on: true, at: 50), .played(track: b.id, at: 60), .create(list: -1, name: "Route", tracks: [b.id], at: 70), .add(list: -1, tracks: [a.id]), .rename(list: 5, name: "Du matin"), .fill(list: 5, tracks: [b.id, a.id]), .favorite(track: 999, on: true, at: 1)])
        XCTAssertEqual([l.tracks[0].favorite, l.tracks[1].plays, l.tracks[1].played], [50, 1, 60])
        XCTAssertEqual(l.playlists.map { $0.name }, ["Du matin", "Route"])
        XCTAssertEqual(l.playlists.map { $0.tracks }, [[b.id, a.id], [b.id, a.id]])
        XCTAssertNil(l.applying([.favorite(track: a.id, on: false, at: 80)]).tracks[0].favorite)
        XCTAssertEqual(l.applying([.delete(list: 5)]).playlists.map { $0.id }, [-1])
        XCTAssertEqual(base.applying([]), base)
    }

    func testNumberFromThePc() throws {
        let c: [Change] = [.add(list: -1, tracks: [3]), .rename(list: 8, name: "x"), .delete(list: -1), .favorite(track: -1, on: true, at: 0)]
        XCTAssertEqual(c.map { $0.renumbered(-1, 12) }, [.add(list: 12, tracks: [3]), .rename(list: 8, name: "x"), .delete(list: 12), .favorite(track: -1, on: true, at: 0)])
        XCTAssertEqual(try JSONDecoder().decode([Change].self, from: JSONEncoder().encode(c)), c, "ils survivent à une fermeture de l'appli")
        XCTAssertEqual(c[0].order.name, "add_to_playlist")
    }

    func testKept() {
        let i = Index([track("A", album: "Marée", track: 1), track("B", album: "Marée", track: 2), track("C")])
        let id = { (t: String) in i.byId.values.first { $0.title == t }!.id }
        let lists = [Playlist(id: 4, name: "x", created: 0, tracks: [id("C")])]
        let t = { (k: Kept) in i.tracks(of: k, playlists: lists, favorites: [id("B")]) }
        XCTAssertEqual([t(.album("marée")), t(.playlist(4)), t(.favorites), t(.track(id("A"))), t(.album("?")), t(.playlist(9)), t(.track(0))], [[id("A"), id("B")], [id("C")], [id("B")], [id("A")], [], [], []])
    }
}

final class OldFilesTests: XCTestCase {
    /// Ce que la 0.3.0 a laissé sur l'iPhone. Une version qui ne saurait plus le lire oublierait tout : un champ nouveau doit pouvoir manquer.
    func testWrittenByAnOlderVersion() throws {
        func read<T: Decodable>(_ type: T.Type, _ s: String) throws -> T { try JSONDecoder().decode(type, from: Data(s.utf8)) }
        let l = try read(Library.self, #"{"tracks":[{"id":7,"title":"Sel","artist":"Nora Velin; Solane","album":"Marée haute","albumKey":"maree","track":2,"year":2021,"duration":183.2,"picture":"abc","added":1798855648055,"plays":3,"played":1798855648056,"kind":"mp3","size":4312345,"web":"morceaux/7-ab.mp3"}],"playlists":[{"id":2,"name":"Du soir","created":1,"tracks":[7]}],"web":"a1b2"}"#)
        XCTAssertEqual([l.tracks[0].title, l.tracks[0].web, l.playlists[0].name, l.web, l.app], ["Sel", "morceaux/7-ab.mp3", "Du soir", "a1b2", nil])
        // Ce qui attend le retour du PC.
        let c = try read([Change].self, #"[{"favorite":{"track":7,"on":true,"at":50}},{"played":{"track":7,"at":60}},{"create":{"list":-1,"name":"Route","tracks":[7],"at":70}},{"rename":{"list":2,"name":"x"}},{"delete":{"list":2}},{"fill":{"list":2,"tracks":[7]}},{"add":{"list":2,"tracks":[7]}}]"#)
        XCTAssertEqual(c, [.favorite(track: 7, on: true, at: 50), .played(track: 7, at: 60), .create(list: -1, name: "Route", tracks: [7], at: 70), .rename(list: 2, name: "x"), .delete(list: 2), .fill(list: 2, tracks: [7]), .add(list: 2, tracks: [7])])
        // Ce qui est téléchargé, et la file d'attente.
        XCTAssertEqual(try read([Kept].self, #"[{"album":{"_0":"maree"}},{"playlist":{"_0":2}},{"favorites":{}},{"track":{"_0":7}}]"#), [.album("maree"), .playlist(2), .favorites, .track(7)])
        let q = try read(Queue.Saved.self, #"{"ids":[7,8],"at":1,"order":[1,0],"source":{"kind":"album","name":"Marée haute","id":"maree"},"loop":"all"}"#)
        XCTAssertEqual([q.ids, [q.at], q.order ?? []], [[7, 8], [1], [1, 0]])
        XCTAssertEqual([q.source?.name, q.loop.rawValue], ["Marée haute", "all"])
    }
}

final class SealedTests: XCTestCase {
    /// L'iPhone vient de redémarrer, et personne ne l'a encore déverrouillé.
    func testFilesNobodyCanRead() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let (a, b) = (dir.appendingPathComponent("pc.json"), dir.appendingPathComponent("file.json"))
        XCTAssertFalse(isSealed([a, b]), "une appli toute neuve")
        try Data("{}".utf8).write(to: a)
        XCTAssertFalse(isSealed([a, b]))
        // Le maître d'une machine lit tout : l'essai n'y apprendrait rien.
        guard getuid() != 0 else { return }
        try FileManager.default.setAttributes([.posixPermissions: 0], ofItemAtPath: a.path)
        XCTAssertTrue(isSealed([b, a]))
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: a.path)
        XCTAssertFalse(isSealed([a]))
    }
}

final class InvitationTests: XCTestCase {
    func testLink() throws {
        let i = try XCTUnwrap(Invitation(URL(string: "platine://relier?h=192.168.1.20,10.0.0.4&p=4533&c=K7QXM2PD9RTV4WYZ&i=0011aabbccddeeff&n=PC%20de%20L%C3%A9a")!))
        XCTAssertEqual(i.hosts, ["192.168.1.20", "10.0.0.4"])
        XCTAssertEqual([i.code, i.pc, i.name], ["K7QXM2PD9RTV4WYZ", "0011aabbccddeeff", "PC de Léa"])
        XCTAssertEqual(i.port, 4533)
        for bad in ["https://exemple.fr", "platine://autre?c=K7QXM2PD9RTV4WYZ&p=1&i=a", "platine://relier?p=4533&i=a&c=court", "platine://relier?p=99999&i=a&c=K7QXM2PD9RTV4WYZ", "platine://relier?p=4533&c=K7QXM2PD9RTV4WYZ"] {
            XCTAssertNil(Invitation(URL(string: bad)!), bad)
        }
        XCTAssertEqual(Invitation(URL(string: "platine://relier?h=exemple.fr,1.2.3&p=4533&c=K7QXM2PD9RTV4WYZ&i=a")!)?.hosts, [], "seulement des adresses")
    }
    func testTypedCode() {
        XCTAssertEqual(Invitation.code(" k7qx-m2pd-9rtv-4wyz "), "K7QXM2PD9RTV4WYZ")
        XCTAssertEqual(Invitation.code("OIL0-0000-0000-0000"), "0110000000000000")
        for bad in ["", "K7QX", "K7QX-M2PD-9RTV-4WYU", "K7QX-M2PD-9RTV-4WYZ1"] { XCTAssertNil(Invitation.code(bad), bad) }
    }
    func testWhoAnswers() throws {
        // Une vraie porte ouverte, sur cette machine.
        #if canImport(Darwin)
        let door = socket(AF_INET, SOCK_STREAM, 0)
        #else
        let door = socket(AF_INET, Int32(SOCK_STREAM.rawValue), 0)
        #endif
        defer { close(door) }
        var a = sockaddr_in()
        a.sin_family = sa_family_t(AF_INET)
        a.sin_addr.s_addr = UInt32(0x7F00_0001).bigEndian
        var size = socklen_t(MemoryLayout<sockaddr_in>.size)
        withUnsafeMutablePointer(to: &a) { p in
            p.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                XCTAssertEqual(bind(door, $0, size), 0)
                XCTAssertEqual(listen(door, 4), 0)
                XCTAssertEqual(getsockname(door, $0, &size), 0)
            }
        }
        let port = Int(UInt16(bigEndian: a.sin_port))
        // 192.0.2.x ne mène nulle part : ces adresses sont réservées aux exemples.
        let start = Date()
        let all = (1...240).map { "192.0.2.\($0)" } + ["127.0.0.1", "pas une adresse"]
        XCTAssertEqual(whoAnswers(all, port, wait: 0.3), ["127.0.0.1"])
        XCTAssertLessThan(Date().timeIntervalSince(start), 3)
        XCTAssertEqual(whoAnswers(["127.0.0.1"], 1, wait: 0.3), [], "porte fermée")
        XCTAssertEqual(whoAnswers([], port, wait: 1), [])
    }

    func testNeighbours() {
        let all = neighbours("192.168.1.20")
        XCTAssertEqual(all.count, 253)
        XCTAssertEqual(Set(all.prefix(2)), ["192.168.1.19", "192.168.1.21"])
        XCTAssertFalse(all.contains("192.168.1.20") || all.contains("192.168.1.0") || all.contains("192.168.1.255"))
        XCTAssertEqual(neighbours("n'importe quoi"), [])
    }

    /// Les mêmes cas que `coeur/src/news.rs`.
    func testVersions() {
        for (a, b, later) in [("0.4.0", "0.3.0", true), ("0.10.0", "0.9.3", true), ("1.0.0", "0.99.99", true), ("0.3.0", "0.3.0", false), ("0.2.9", "0.3.0", false), ("0.4", "0.3.0", false), ("0.4.0-essai", "0.3.0", false), ("", "0.3.0", false)] {
            XCTAssertEqual(newer(a, b), later, "\(a) et \(b)")
        }
    }

    /// Un fichier d'Apple est une enveloppe binaire, avec une liste lisible au milieu.
    func testSignature() {
        let list = """
        <?xml version="1.0" encoding="UTF-8"?>
        <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
        <plist version="1.0"><dict><key>CreationDate</key><date>2027-01-02T09:00:00Z</date><key>ExpirationDate</key><date>2027-01-09T09:00:00Z</date><key>TimeToLive</key><integer>7</integer></dict></plist>
        """
        let whole = Data([0x30, 0x82, 0x1F, 0x00, 0xFF, 0x3C]) + Data(list.utf8) + Data([0xA0, 0x82, 0x00, 0x3C])
        let end = expiry(of: whole)
        XCTAssertEqual(end, Date(timeIntervalSince1970: 1_799_485_200))
        XCTAssertEqual(end.map { deadline($0, zone: TimeZone(secondsFromGMT: 3600)!) }, "samedi vers 10 h")
        XCTAssertNil(expiry(of: Data("rien".utf8)))
        XCTAssertNil(expiry(of: Data()))
    }

    /// La file, manipulée au hasard : le morceau en cours ne change jamais sans qu'on le demande. Les mêmes règles que `lib.test.ts`.
    func testRandomQueue() {
        for seed in 1...400 {
            var x = seed * 48271
            func random() -> Double {
                x = (x * 48271) % 2_147_483_647
                return Double(x - 1) / 2_147_483_646
            }
            func roll(_ n: Int) -> Int { Int(random() * Double(n)) }
            var q = Queue()
            var story = ["histoire \(seed)"]
            for _ in 0..<40 {
                let now = q.now, what = roll(8), ids = (0..<roll(6)).map { _ in roll(9) }
                story.append("\(what) \(ids)")
                switch what {
                case 0 where !ids.isEmpty: q.fill(ids, start: roll(2) == 1 ? roll(ids.count) : nil, source: Source(kind: .library, name: "x"), shuffle: roll(2) == 1, chance: random)
                case 1: q.setShuffle(q.order == nil, chance: random)
                case 2: q.insert(ids, roll(2) == 1 ? .next : .end)
                case 3 where !q.entries.isEmpty: q.remove(q.entries[roll(q.entries.count)].key)
                case 4 where !q.entries.isEmpty: q.move(from: roll(q.entries.count), to: roll(q.entries.count))
                case 5:
                    let gone = roll(3)
                    q.keep { $0 % 3 != gone }
                case 6: q.loop = [.off, .all, .one][roll(3)]
                case 7: if let to = q.next(auto: roll(2) == 1) { q.at = to }
                default: break
                }
                let told = story.joined(separator: " > ")
                if what != 0, what != 7, let now { XCTAssertEqual(q.now, now, told) }
                let keys = q.entries.map { $0.key }
                XCTAssertEqual(Set(keys).count, keys.count, told)
                XCTAssertTrue(q.at >= -1 && q.at < keys.count, told)
                if let o = q.order { XCTAssertEqual(o.map { $0.key }.sorted(), keys.sorted(), told) }
                for to in [q.next(auto: true), q.next(auto: false)] { if let to { XCTAssertTrue(keys.indices.contains(to), told) } }
                if let to = q.previous, !keys.isEmpty { XCTAssertTrue(keys.indices.contains(to), told) }
                // Fermée puis rouverte, c'est la même.
                let back = Queue(q.saved) { _ in true }
                XCTAssertEqual(back.entries.map { $0.id }, q.entries.map { $0.id }, told)
                XCTAssertEqual(back.order?.map { $0.id }, q.order?.map { $0.id }, told)
                if q.at >= 0 { XCTAssertEqual(back.at, q.at, told) }
            }
        }
    }
}
