import SwiftUI

enum AlbumSort: String, CaseIterable {
    case recent, title, artist, year
    var name: String { [.recent: "Ajoutés récemment", .title: "Titre", .artist: "Artiste", .year: "Année"][self]! }
    func callAsFunction(_ list: [Album]) -> [Album] {
        switch self {
        case .recent: return list
        case .title: return list.map { (Name($0.title), $0) }.sorted { $0.0 < $1.0 }.map { $0.1 }
        case .artist: return list.map { (Name($0.artist), $0.year ?? 0, $0) }.sorted { $0.0 < $1.0 || (!($1.0 < $0.0) && $0.1 < $1.1) }.map { $0.2 }
        case .year: return list.enumerated().sorted { ($1.element.year ?? 0, $0.offset) < ($0.element.year ?? 0, $1.offset) }.map { $0.element }
        }
    }
}
extension TrackSort {
    var name: String { [.recent: "Ajoutés récemment", .title: "Titre", .artist: "Artiste", .plays: "Les plus écoutés"][self]! }
}

/// Ma musique.
struct MusicScreen: View {
    enum Part: String, CaseIterable { case albums = "Albums", artists = "Artistes", tracks = "Titres", favorites = "Favoris", playlists = "Playlists" }
    @AppStorage("partie") private var part = Part.albums
    @AppStorage("tri albums") private var albumSort = AlbumSort.recent
    @AppStorage("tri titres") private var trackSort = TrackSort.recent
    @EnvironmentObject private var store: Store
    @EnvironmentObject private var link: Link
    @State private var albums = Memo<[Album]>()
    @State private var tracks = Memo<[Track]>()

    var body: some View {
        Page(refresh: true) {
            HStack(alignment: .bottom) {
                Title("Ma musique")
                Spacer()
                sorting
            }
            Away().padding(.top, 12)
            Segments(choice: $part).padding(.top, 14).padding(.bottom, 18)
            if !store.known { waiting } else if store.index.byId.isEmpty {
                Empty(icon: "music.note", title: "Aucun morceau", text: "Ajoute un dossier de musique dans Platine, sur ton PC.")
            } else {
                switch part {
                case .albums: AlbumsPart(albums: albums("\(store.revision) \(albumSort)") { albumSort(store.index.albums) })
                case .artists: ArtistsPart()
                case .tracks: TracksPart(tracks: tracks("\(store.revision) \(trackSort)") { Index.sort(Array(store.index.byId.values), trackSort) })
                case .favorites: FavoritesPart()
                case .playlists: PlaylistsPart()
                }
            }
        }
    }

    @ViewBuilder private var sorting: some View {
        if part == .albums || part == .tracks {
            Menu {
                if part == .albums {
                    Picker("Trier", selection: $albumSort) { ForEach(AlbumSort.allCases, id: \.self) { Text($0.name) } }
                } else {
                    Picker("Trier", selection: $trackSort) { ForEach(TrackSort.allCases, id: \.self) { Text($0.name) } }
                }
            } label: { RoundFace(icon: "arrow.up.arrow.down", size: 40) }
                .accessibilityLabel("Trier")
        }
    }

    private var waiting: some View {
        VStack(spacing: 16) {
            if link.state == .away || link.state == .stranger {
                Empty(icon: "desktopcomputer", title: "Ton PC ne répond pas", text: "Ta musique apparaîtra ici dès qu’il sera allumé, avec Platine ouvert.")
            } else {
                ProgressView().controlSize(.large).padding(.top, 90)
                Text("Je récupère ta musique…").font(.callout).foregroundStyle(Color.soft)
            }
        }
        .frame(maxWidth: .infinity)
    }
}

/// Ni PC ni web : on le dit, sans empêcher d'écouter ce qui est là.
struct Away: View {
    @EnvironmentObject private var link: Link
    @EnvironmentObject private var nav: Nav
    @EnvironmentObject private var store: Store

    var body: some View {
        if store.known, link.source == .none, link.state == .away || link.state == .stranger {
            Button { nav.open(.pc) } label: {
                HStack(spacing: 10) {
                    Image(systemName: link.state == .stranger ? "lock" : "wifi.slash").font(.footnote.weight(.semibold)).foregroundStyle(Color.alert)
                    Text(link.state == .stranger ? "Ton PC ne connaît plus cet iPhone" : link.pass == nil ? "Ton PC ne répond pas : il reste ce qui est téléchargé" : "Pas de réseau : il reste ce qui est téléchargé").font(.subheadline).lineLimit(2).multilineTextAlignment(.leading)
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 14).padding(.vertical, 11)
                .glass(16)
            }
            .buttonStyle(Press(scale: 0.985))
        }
    }
}

/// Le choix entre les parties de la bibliothèque.
private struct Segments: View {
    @Binding var choice: MusicScreen.Part
    @Namespace private var space

    var body: some View {
        HStack(spacing: 0) {
            ForEach(MusicScreen.Part.allCases, id: \.self) { p in
                let on = choice == p
                Button {
                    Touch.light()
                    withAnimation(.spring(response: 0.32, dampingFraction: 0.82)) { choice = p }
                } label: {
                    Text(p.rawValue).font(.subheadline.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.7)
                        .foregroundStyle(on ? .white : Color.soft)
                        .padding(.horizontal, 5)
                        .frame(maxWidth: .infinity, minHeight: 42)
                        .background {
                            if on {
                                RoundedRectangle(cornerRadius: 16, style: .continuous).fill(.white.opacity(0.14))
                                    .overlay { RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(LinearGradient.rim.opacity(0.8), lineWidth: 1) }
                                    .matchedGeometryEffect(id: "partie", in: space)
                            }
                        }
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(4)
        .glass(20)
    }
}

struct AlbumsPart: View {
    let albums: [Album]
    var body: some View {
        if albums.isEmpty {
            Empty(icon: "square.stack", title: "Aucun album", text: "Tes morceaux sont dans « Titres ».")
        } else {
            LazyVGrid(columns: twoColumns, spacing: 20) { ForEach(albums) { AlbumCard(album: $0) } }
        }
    }
}

private struct ArtistsPart: View {
    @EnvironmentObject private var store: Store
    var body: some View {
        ForEach(store.index.artists) { ArtistRow(artist: $0) }
    }
}

struct ArtistRow: View {
    let artist: Artist
    var body: some View {
        LinkRow(page: .artist(artist.key), title: artist.name, text: [artist.albums.isEmpty ? nil : count(artist.albums.count, "album"), count(artist.tracks.count, "titre")].compactMap { $0 }.joined(separator: " · ")) {
            Cover(picture: artist.picture, small: true, radius: 26)
        }
    }
}

private struct TracksPart: View {
    let tracks: [Track]
    var body: some View {
        let ids = tracks.map { $0.id }, source = Source(kind: .library, name: "Titres")
        PlayAll(ids: ids, source: source, text: count(ids.count, "titre"))
        ForEach(Array(tracks.enumerated()), id: \.element.id) { i, t in
            TrackRow(track: t) { Everything.shared.player.play(ids, from: source, at: i) }.contextMenu { Menus.track(t) }
        }
    }
}

/// Deux boutons au-dessus d'une longue liste.
struct PlayAll: View {
    let ids: [Int]
    let source: Source
    let text: String
    var body: some View {
        HStack(spacing: 10) {
            Text(text).font(.subheadline).foregroundStyle(Color.soft).padding(.leading, 4)
            Spacer()
            Round(icon: "shuffle", label: "Lecture aléatoire", size: 42) { Everything.shared.player.play(ids, from: source, shuffle: true) }
            Round(icon: "play.fill", label: "Tout lire", size: 42) { Everything.shared.player.play(ids, from: source, shuffle: false) }
        }
        .padding(.bottom, 8)
    }
}

private struct FavoritesPart: View {
    @EnvironmentObject private var store: Store
    var body: some View { FavoritesList(tracks: store.liked) }
}

struct FavoritesList: View {
    let tracks: [Track]
    var body: some View {
        if tracks.isEmpty {
            Empty(icon: "heart", title: "Aucun favori", text: "Touche le cœur pendant qu’un morceau joue : il viendra se ranger ici, et sur ton PC.")
        } else {
            let ids = tracks.map { $0.id }, source = Source(kind: .favorites, name: "Favoris")
            Actions(ids: ids, source: source, kept: .favorites).padding(.bottom, 12)
            ForEach(Array(tracks.enumerated()), id: \.element.id) { i, t in
                TrackRow(track: t) { Everything.shared.player.play(ids, from: source, at: i) }.contextMenu { Menus.track(t) }
            }
        }
    }
}

private struct PlaylistsPart: View {
    @EnvironmentObject private var store: Store
    @EnvironmentObject private var nav: Nav
    var body: some View {
        Wide(title: "Créer une playlist", icon: "plus") { nav.ask = .create([]) }.padding(.bottom, 10)
        ForEach(store.playlists) { PlaylistRow(list: $0) }
        if store.playlists.isEmpty {
            Empty(icon: "music.note.list", title: "Aucune playlist", text: "Celles que tu crées ici apparaissent aussi sur ton PC.")
        }
    }
}

struct PlaylistRow: View {
    let list: Playlist
    @EnvironmentObject private var store: Store
    var body: some View {
        LinkRow(page: .playlist(list.id), title: list.name, text: count(list.tracks.count, "titre")) {
            Mosaic(pictures: store.tracks(Array(list.tracks.prefix(40))).map { $0.picture }, radius: 14)
        }
        .contextMenu {
            Menus.list(list.tracks, kept: .playlist(list.id), name: list.name)
            Button { Everything.shared.nav.ask = .rename(list.id, list.name) } label: { Label("Renommer", systemImage: "pencil") }
            Button(role: .destructive) { Everything.shared.nav.ask = .delete(list.id, list.name) } label: { Label("Supprimer", systemImage: "trash") }
        }
    }
}
