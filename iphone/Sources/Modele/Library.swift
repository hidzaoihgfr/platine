import Foundation

/// Ce que le PC sait d'un morceau.
struct Track: Codable, Identifiable, Equatable {
    let id: Int
    let title: String
    /// Plusieurs artistes sont séparés par « ; ». Vide : inconnu.
    let artist: String
    let album: String?
    let albumArtist: String?
    /// Les morceaux d'un même album ont la même clé. Vide : hors album.
    let albumKey: String
    let track: Int?
    let disc: Int?
    let year: Int?
    /// En secondes. Zéro : inconnue.
    let duration: Double
    let picture: String?
    let added: Int
    /// Quand il est entré dans les favoris, en millisecondes.
    var favorite: Int?
    var plays: Int
    var played: Int?
    /// « mp3 », « flac »…
    let kind: String
    /// En octets.
    let size: Int
    /// Son nom dans la copie en ligne, s'il y est.
    var web: String? = nil
}

struct Playlist: Codable, Identifiable, Equatable {
    var id: Int
    var name: String
    let created: Int
    var tracks: [Int]
}

struct Library: Codable, Equatable {
    var tracks: [Track] = []
    var playlists: [Playlist] = []
    /// Dit qu'il existe une copie en ligne, et quelle clé l'ouvre : celle qui porte la même marque.
    var web: String? = nil
    /// Pour la copie en ligne : quand le PC l'a faite, en millisecondes.
    var at: Int? = nil
    /// La dernière version de l'appli iPhone. C'est le PC qui se tient au courant.
    var app: String? = nil
}

struct Album: Identifiable, Equatable {
    let key: String
    let title: String
    /// Celui de l'album, ou « Artistes variés ».
    let artist: String
    /// Vide pour un album d'artistes variés.
    let artistKey: String
    let year: Int?
    let picture: String?
    let tracks: [Track]
    let duration: Double
    let added: Int
    var id: String { key }
    static func == (a: Album, b: Album) -> Bool { a.key == b.key && a.tracks == b.tracks }
}

struct Artist: Identifiable, Equatable {
    let key: String
    let name: String
    let picture: String?
    let albums: [Album]
    let tracks: [Track]
    var id: String { key }
    static func == (a: Artist, b: Artist) -> Bool { a.key == b.key && a.tracks == b.tracks }
}

let unknownArtist = "Artiste inconnu"
private let variousArtists = "Artistes variés"
private let various: Set = ["various artists", "various", "va", "v.a.", "artistes varies", "artistes divers", "divers", "compilation", "compilations"]

/// Sans majuscules ni accents : « Élan » et « elan » sont le même mot.
func plain(_ s: String) -> String {
    var t = s.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
    guard t.utf8.contains(where: { $0 > 127 || $0 == 96 }) else { return t }
    for (from, to) in [("’", "'"), ("`", "'"), ("´", "'"), ("œ", "oe"), ("æ", "ae")] { t = t.replacingOccurrences(of: from, with: to) }
    return t
}

private let joints = try! NSRegularExpression(pattern: #"\s*;\s*|\s+\(?(?:feat|ft|featuring)\.?\s+"#, options: .caseInsensitive)

/// « Un; Deux feat. Trois » : tous ceux qui jouent, le premier d'abord.
func performers(_ artist: String) -> [String] {
    var parts: [String] = []
    var from = artist.startIndex
    for m in joints.matches(in: artist, range: NSRange(artist.startIndex..., in: artist)) {
        guard let r = Range(m.range, in: artist) else { continue }
        parts.append(String(artist[from..<r.lowerBound]))
        from = r.upperBound
    }
    parts.append(String(artist[from...]))
    return parts
        .map { (!$0.contains("(") && $0.hasSuffix(")") ? String($0.dropLast()) : $0).trimmingCharacters(in: .whitespaces) }
        .filter { !$0.isEmpty }
}

/// Comme on l'écrit à l'écran.
func artistName(_ artist: String) -> String {
    let names = artist.split(separator: ";").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    return names.isEmpty ? unknownArtist : names.joined(separator: ", ")
}

func artistKey(_ name: String) -> String {
    let k = plain(name)
    return k.isEmpty ? "?" : k
}

/// Un nom prêt à être rangé : « 9 » avant « 10 », sans s'arrêter aux guillemets ni aux accents.
struct Name: Comparable {
    let text: String
    init(_ s: String) {
        let p = plain(s)
        let bare = String(p.unicodeScalars.filter { !CharacterSet.punctuationCharacters.contains($0) }).trimmingCharacters(in: .whitespaces)
        text = bare.isEmpty ? p : bare
    }
    static func order(_ a: Name, _ b: Name) -> ComparisonResult { a.text.compare(b.text, options: .numeric) }
    static func < (a: Name, b: Name) -> Bool { order(a, b) == .orderedAscending }
}

/// Range une liste d'après plusieurs critères, calculés une seule fois par élément.
private func sorted<T, K>(_ list: [T], key: (T) -> K, _ before: (K, K) -> Bool) -> [T] {
    list.map { (key($0), $0) }.sorted { before($0.0, $1.0) }.map { $0.1 }
}

/// Le plus grand d'abord ; à égalité, la suite décide.
private func larger<N: Comparable>(_ a: N, _ b: N, else next: @autoclosure () -> Bool) -> Bool { a != b ? a > b : next() }

/// La place d'un morceau dans son album.
private struct Spot: Comparable {
    let disc: Int, track: Int, title: Name, id: Int
    init(_ t: Track) { disc = t.disc ?? 1; track = t.track ?? 9999; title = Name(t.title); id = t.id }
    static func < (a: Spot, b: Spot) -> Bool {
        if a.disc != b.disc { return a.disc < b.disc }
        if a.track != b.track { return a.track < b.track }
        switch Name.order(a.title, b.title) {
        case .orderedAscending: return true
        case .orderedDescending: return false
        case .orderedSame: return a.id < b.id
        }
    }
}

enum TrackSort: String, Codable, CaseIterable { case recent, title, artist, plays }

/// La bibliothèque, rangée en albums et en artistes.
struct Index {
    private(set) var byId: [Int: Track] = [:]
    /// Les derniers arrivés d'abord.
    private(set) var albums: [Album] = []
    private(set) var albumByKey: [String: Album] = [:]
    private(set) var artists: [Artist] = []
    private(set) var artistByKey: [String: Artist] = [:]
    private(set) var duration = 0.0
    /// Ce que la recherche compare, par morceau.
    private var words: [(track: Track, text: String)] = []

    init() {}

    init(_ tracks: [Track]) {
        // Le même artiste revient souvent : chaque nom n'est découpé qu'une fois.
        var cut: [String: [String]] = [:]
        func players(_ artist: String) -> [String] {
            if let p = cut[artist] { return p }
            let p = performers(artist)
            cut[artist] = p
            return p
        }
        var keys: [String: String] = [:]
        func key(_ name: String) -> String {
            if let k = keys[name] { return k }
            let k = artistKey(name)
            keys[name] = k
            return k
        }

        var groups: [String: [Track]] = [:]
        words.reserveCapacity(tracks.count)
        for t in tracks {
            byId[t.id] = t
            words.append((t, plain("\(t.title) \(t.artist) \(t.album ?? "") \(t.albumArtist ?? "")")))
            duration += t.duration
            if !t.albumKey.isEmpty { groups[t.albumKey, default: []].append(t) }
        }

        for (k, unsorted) in groups {
            let list = sorted(unsorted, key: Spot.init, <)
            let first = list[0]
            let named = list.lazy.compactMap { $0.albumArtist }.first
            let leads = Set(list.map { key(players($0.artist).first ?? "") })
            let mixed = named.map { various.contains(plain($0)) } ?? (leads.count > 1)
            albums.append(Album(
                key: k,
                title: first.album ?? "",
                artist: mixed ? variousArtists : named.map(artistName) ?? players(first.artist).first ?? unknownArtist,
                artistKey: mixed ? "" : key(players(named ?? first.artist).first ?? ""),
                year: list.lazy.compactMap { $0.year }.first,
                picture: list.lazy.compactMap { $0.picture }.first,
                tracks: list,
                duration: list.reduce(0) { $0 + $1.duration },
                added: list.map { $0.added }.max() ?? 0))
        }
        albums = sorted(albums, key: { ($0.added, Name($0.title)) }) { a, b in larger(a.0, b.0, else: a.1 < b.1) }
        albumByKey = Dictionary(uniqueKeysWithValues: albums.map { ($0.key, $0) })

        // Un artiste a sa place dans la liste s'il mène un morceau ou un album ; un invité n'en a une que sur sa page.
        struct Draft { var name: String; var albums: [Album] = []; var tracks: [Track] = [] }
        var drafts: [String: Draft] = [:]
        func add(_ name: String, _ change: (inout Draft) -> Void) { change(&drafts[key(name), default: Draft(name: name.isEmpty ? unknownArtist : name)]) }
        for a in albums where !a.artistKey.isEmpty {
            let named = a.tracks.lazy.compactMap { $0.albumArtist }.first
            add(players(named ?? a.tracks[0].artist).first ?? "") { $0.albums.append(a) }
        }
        var guests: [(String, Track)] = []
        for t in tracks {
            let all = players(t.artist)
            add(all.first ?? "") { $0.tracks.append(t) }
            for o in all.dropFirst() { guests.append((key(o), t)) }
        }
        for (k, t) in guests { drafts[k]?.tracks.append(t) }
        for (k, d) in drafts {
            let list = sorted(d.albums, key: { ($0.year ?? 0, Name($0.title)) }) { a, b in larger(a.0, b.0, else: a.1 < b.1) }
            artistByKey[k] = Artist(key: k, name: d.name, picture: list.lazy.compactMap { $0.picture }.first ?? d.tracks.lazy.compactMap { $0.picture }.first, albums: list, tracks: d.tracks)
        }
        // Les inconnus ferment la marche.
        artists = sorted(Array(artistByKey.values), key: { ($0.key == "?" ? 0 : 1, Name($0.name)) }) { a, b in larger(a.0, b.0, else: a.1 < b.1) }
    }

    /// Chaque mot tapé doit se trouver quelque part. Les noms qui commencent par la recherche passent devant.
    func search(_ query: String) -> Found {
        let parts = plain(query).split(whereSeparator: { $0.isWhitespace }).map(String.init)
        guard !parts.isEmpty else { return Found() }
        let typed = parts.joined(separator: " ")
        func has(_ text: String) -> Bool { parts.allSatisfy { text.contains($0) } }
        // Deux : commence par ce qui est tapé. Un : un de ses mots commence ainsi. Zéro : le contient.
        func rank(_ name: String) -> Int {
            let n = plain(name)
            return n.hasPrefix(typed) ? 2 : n.contains(" " + typed) ? 1 : 0
        }
        func best<T>(_ list: [T], _ name: (T) -> String) -> [T] {
            sorted(list, key: { (rank(name($0)), Name(name($0))) }) { a, b in larger(a.0, b.0, else: a.1 < b.1) }
        }
        return Found(
            tracks: best(words.filter { has($0.text) }.map { $0.track }) { $0.title },
            albums: best(albums.filter { has(plain("\($0.title) \($0.artist)")) }) { $0.title },
            artists: best(artists.filter { $0.key != "?" && has($0.key) }) { $0.name })
    }

    struct Found {
        var tracks: [Track] = []
        var albums: [Album] = []
        var artists: [Artist] = []
        var isEmpty: Bool { tracks.isEmpty && albums.isEmpty && artists.isEmpty }
    }

    static func sort(_ tracks: [Track], _ how: TrackSort) -> [Track] {
        switch how {
        case .recent: return sorted(tracks, key: { ($0.added, Spot($0)) }) { a, b in larger(a.0, b.0, else: a.1 < b.1) }
        case .plays: return sorted(tracks, key: { ($0.plays, $0.played ?? 0, Name($0.title)) }) { a, b in larger(a.0, b.0, else: larger(a.1, b.1, else: a.2 < b.2)) }
        case .title: return sorted(tracks, key: { (Name($0.title), $0.id) }) { a, b in
                let what = Name.order(a.0, b.0)
                return what == .orderedSame ? a.1 < b.1 : what == .orderedAscending
            }
        case .artist: return sorted(tracks, key: { (Name($0.artist), Name($0.album ?? ""), Spot($0)) }) { a, b in
                let who = Name.order(a.0, b.0), which = Name.order(a.1, b.1)
                if who != .orderedSame { return who == .orderedAscending }
                return which == .orderedSame ? a.2 < b.2 : which == .orderedAscending
            }
        }
    }
}
