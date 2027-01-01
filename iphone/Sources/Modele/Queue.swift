import Foundation

/// Un morceau dans la file. Le même peut y être deux fois : la clé, elle, est unique.
struct Entry: Equatable, Identifiable {
    let key: Int
    let id: Int
    private static var last = 0
    init(_ id: Int) {
        Entry.last += 1
        key = Entry.last
        self.id = id
    }
}

/// D'où vient la file.
struct Source: Codable, Equatable {
    enum Kind: String, Codable { case album, artist, playlist, favorites, library, search, downloads }
    var kind: Kind
    var id: String = ""
    var name: String
}

enum Repeat: String, Codable { case off, all, one }

/// La file d'attente. Rien ici ne joue de son : que des listes, faciles à vérifier. Les mêmes règles que sur le PC.
struct Queue: Equatable {
    var entries: [Entry] = []
    /// Le morceau en cours. -1 : rien.
    var at = -1
    /// L'ordre d'avant le mélange. Nul sans mélange.
    var order: [Entry]?
    var source: Source?
    var loop = Repeat.off

    typealias Chance = () -> Double
    static let chance: Chance = { Double.random(in: 0..<1) }

    var now: Entry? { entries.indices.contains(at) ? entries[at] : nil }
    /// Ce qui vient après, dans l'ordre.
    var upcoming: ArraySlice<Entry> { at + 1 < entries.count && at >= 0 ? entries[(at + 1)...] : [] }

    private static func mixed(_ list: [Entry], _ chance: Chance) -> [Entry] {
        var a = list
        for i in stride(from: a.count - 1, to: 0, by: -1) { a.swapAt(i, Int(chance() * Double(i + 1))) }
        return a
    }

    /// Une nouvelle file. `start` : le morceau choisi ; sans lui, le mélange décide du premier.
    mutating func fill(_ ids: [Int], start: Int?, source: Source, shuffle: Bool, chance: Chance = Queue.chance) {
        let list = ids.map { Entry($0) }
        self.source = source
        guard shuffle else {
            entries = list
            at = list.isEmpty ? -1 : start ?? 0
            order = nil
            return
        }
        let first = start.map { [list[$0]] } ?? []
        entries = first + Queue.mixed(list.filter { e in !first.contains(e) }, chance)
        at = list.isEmpty ? -1 : 0
        order = list
    }

    mutating func setShuffle(_ on: Bool, chance: Chance = Queue.chance) {
        guard on != (order != nil) else { return }
        let now = now
        if let order {
            entries = order
            at = now.flatMap { order.firstIndex(of: $0) } ?? -1
            self.order = nil
        } else {
            order = entries
            entries = (now.map { [$0] } ?? []) + Queue.mixed(entries.filter { $0 != now }, chance)
            at = now == nil ? -1 : 0
        }
    }

    /// Le suivant. `auto` : le morceau s'est terminé tout seul. Nul : la file est finie.
    func next(auto: Bool) -> Int? {
        if at < 0 { return nil }
        if auto && loop == .one { return at }
        if at + 1 < entries.count { return at + 1 }
        return loop == .off ? nil : 0
    }

    var previous: Int? { at < 0 ? nil : at > 0 ? at - 1 : loop == .all ? entries.count - 1 : 0 }

    enum Where { case next, end }
    /// Glisse des morceaux juste après celui en cours, ou tout à la fin.
    mutating func insert(_ ids: [Int], _ place: Where) {
        let added = ids.map { Entry($0) }
        let now = now
        func put(_ list: [Entry]) -> [Entry] {
            guard place == .next else { return list + added }
            let i = now.flatMap { list.firstIndex(of: $0) } ?? -1
            return Array(list[..<(i + 1)]) + added + Array(list[(i + 1)...])
        }
        entries = put(entries)
        order = order.map(put)
        if at < 0 && !added.isEmpty { at = 0 }
    }

    /// Retire un morceau à venir ou déjà passé. Celui en cours ne se retire pas.
    mutating func remove(_ key: Int) {
        guard let i = entries.firstIndex(where: { $0.key == key }), i != at else { return }
        entries.remove(at: i)
        order?.removeAll { $0.key == key }
        if i < at { at -= 1 }
    }

    /// Déplace un morceau. Sans mélange, l'ordre change pour de bon ; avec, celui d'avant le mélange ne bouge pas.
    mutating func move(from: Int, to: Int) {
        guard entries.indices.contains(from), entries.indices.contains(to) else { return }
        let now = now
        entries.insert(entries.remove(at: from), at: to)
        at = now.flatMap { entries.firstIndex(of: $0) } ?? -1
    }

    /// Ne garde que le morceau en cours.
    mutating func clear() {
        let now = now
        entries = now.map { [$0] } ?? []
        at = now == nil ? -1 : 0
        if order != nil { order = entries }
    }

    /// Oublie les morceaux qui ne sont plus dans la bibliothèque, sauf celui en cours.
    mutating func keep(_ exists: (Int) -> Bool) {
        let now = now
        let ok: (Entry) -> Bool = { $0 == now || exists($0.id) }
        guard !entries.allSatisfy(ok) else { return }
        entries = entries.filter(ok)
        order = order?.filter(ok)
        at = now.flatMap { entries.firstIndex(of: $0) } ?? -1
    }

    /// Ce qui suffit à retrouver la file au prochain lancement.
    struct Saved: Codable, Equatable {
        var ids: [Int]
        var at: Int
        /// Place de chaque morceau dans l'ordre d'avant le mélange.
        var order: [Int]?
        var source: Source?
        var loop: Repeat
    }

    var saved: Saved {
        let place = Dictionary(uniqueKeysWithValues: entries.enumerated().map { ($1.key, $0) })
        return Saved(ids: entries.map { $0.id }, at: at, order: order?.compactMap { place[$0.key] }, source: source, loop: loop)
    }

    init() {}

    init(_ s: Saved, exists: (Int) -> Bool) {
        entries = s.ids.map { Entry($0) }
        at = entries.indices.contains(s.at) ? s.at : entries.isEmpty ? -1 : 0
        if let o = s.order, o.count == entries.count, Set(o) == Set(entries.indices) { order = o.map { entries[$0] } }
        source = s.source
        loop = s.loop
        // Au lancement rien ne joue encore : un morceau disparu n'a pas à rester, même s'il était en cours.
        if let now, !exists(now.id) {
            guard let other = entries.indices.first(where: { $0 > at && exists(entries[$0].id) }) ?? entries.firstIndex(where: { exists($0.id) }) else {
                let loop = loop
                self = Queue()
                self.loop = loop
                return
            }
            at = other
        }
        keep(exists)
    }
}
