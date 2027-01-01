import Foundation

/// Ce que l'on garde sur l'iPhone : un album, une playlist, les favoris, ou un morceau seul.
/// Une playlist gardée suit la sienne : un morceau qu'on y ajoute se télécharge tout seul.
enum Kept: Codable, Hashable {
    case album(String)
    case playlist(Int)
    case favorites
    case track(Int)
}

extension Index {
    /// Les morceaux que cela représente, dans l'ordre.
    func tracks(of kept: Kept, playlists: [Playlist], favorites: [Int]) -> [Int] {
        switch kept {
        case let .album(key): return albumByKey[key]?.tracks.map { $0.id } ?? []
        case let .playlist(id): return playlists.first { $0.id == id }?.tracks ?? []
        case .favorites: return favorites
        case let .track(id): return byId[id] == nil ? [] : [id]
        }
    }
}
