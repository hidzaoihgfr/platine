import Foundation

/// Ce que l'iPhone change dans la bibliothèque. Loin du PC, les changements attendent leur tour, et se voient déjà.
enum Change: Codable, Equatable {
    case favorite(track: Int, on: Bool, at: Int)
    case played(track: Int, at: Int)
    /// Le PC donnera son vrai numéro à la playlist. D'ici là, elle en porte un provisoire, négatif.
    case create(list: Int, name: String, tracks: [Int], at: Int)
    case rename(list: Int, name: String)
    case delete(list: Int)
    case fill(list: Int, tracks: [Int])
    case add(list: Int, tracks: [Int])

    /// La demande à faire au PC.
    var order: (name: String, args: [String: Any]) {
        switch self {
        case let .favorite(track, on, _): return ("set_favorite", ["id": track, "on": on])
        case let .played(track, _): return ("count_play", ["id": track])
        case let .create(_, name, tracks, _): return ("create_playlist", ["name": name, "tracks": tracks])
        case let .rename(list, name): return ("rename_playlist", ["id": list, "name": name])
        case let .delete(list): return ("delete_playlist", ["id": list])
        case let .fill(list, tracks): return ("set_playlist", ["id": list, "tracks": tracks])
        case let .add(list, tracks): return ("add_to_playlist", ["id": list, "tracks": tracks])
        }
    }

    /// Le même changement, une fois le vrai numéro de la playlist connu.
    func renumbered(_ old: Int, _ new: Int) -> Change {
        switch self {
        case let .rename(l, name) where l == old: return .rename(list: new, name: name)
        case let .delete(l) where l == old: return .delete(list: new)
        case let .fill(l, tracks) where l == old: return .fill(list: new, tracks: tracks)
        case let .add(l, tracks) where l == old: return .add(list: new, tracks: tracks)
        default: return self
        }
    }
}

extension Library {
    /// La bibliothèque telle qu'elle sera quand le PC aura tout reçu.
    func applying(_ changes: [Change]) -> Library {
        guard !changes.isEmpty else { return self }
        var l = self
        let place = Dictionary(l.tracks.enumerated().map { ($1.id, $0) }, uniquingKeysWith: { a, _ in a })
        func edit(_ list: Int, _ change: (inout Playlist) -> Void) {
            if let i = l.playlists.firstIndex(where: { $0.id == list }) { change(&l.playlists[i]) }
        }
        for c in changes {
            switch c {
            case let .favorite(track, on, at):
                if let i = place[track] { l.tracks[i].favorite = on ? l.tracks[i].favorite ?? at : nil }
            case let .played(track, at):
                if let i = place[track] { l.tracks[i].plays += 1; l.tracks[i].played = at }
            case let .create(list, name, tracks, at):
                l.playlists.append(Playlist(id: list, name: name, created: at, tracks: tracks))
            case let .rename(list, name): edit(list) { $0.name = name }
            case let .delete(list): l.playlists.removeAll { $0.id == list }
            case let .fill(list, tracks): edit(list) { $0.tracks = tracks }
            case let .add(list, tracks): edit(list) { $0.tracks += tracks }
            }
        }
        return l
    }
}
