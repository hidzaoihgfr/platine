import SwiftUI

/// L'en-tête d'un album ou d'une playlist : la pochette, et le nom à côté.
private struct Head<Art: View, Under: View>: View {
    let title: String
    @ViewBuilder let art: () -> Art
    @ViewBuilder let under: () -> Under

    var body: some View {
        HStack(alignment: .center, spacing: 18) {
            art().frame(width: 150, height: 150).shadow(color: .black.opacity(0.45), radius: 20, y: 14)
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(.title.weight(.semibold)).tracking(-0.7).lineLimit(4).minimumScaleFactor(0.6).accessibilityAddTraits(.isHeader)
                under()
            }
            Spacer(minLength: 0)
        }
        .padding(.top, 10)
        .padding(.bottom, 20)
    }
}

struct AlbumScreen: View {
    let key: String
    @EnvironmentObject private var store: Store

    var body: some View {
        let album = store.index.albumByKey[key]
        Page(picture: album?.picture) {
            if let a = album {
                let ids = a.tracks.map { $0.id }, source = Source(kind: .album, id: key, name: a.title)
                Head(title: a.title) { Cover(picture: a.picture, radius: 26) } under: {
                    if a.artistKey.isEmpty { Text(a.artist).font(.subheadline).foregroundStyle(Color.soft) } else {
                        NavigationLink(value: Nav.Page.artist(a.artistKey)) { Text(a.artist).font(.subheadline).foregroundStyle(Color.soft).underline(false) }.buttonStyle(Press())
                    }
                    Text([a.year.map(String.init), count(a.tracks.count, "titre"), total(a.duration)].compactMap { $0 }.joined(separator: " · ")).font(.subheadline).foregroundStyle(Color.soft)
                }
                Actions(ids: ids, source: source, kept: .album(key)).padding(.bottom, 14)
                let discs = Set(a.tracks.map { $0.disc ?? 1 }).count > 1
                ForEach(Array(a.tracks.enumerated()), id: \.element.id) { i, t in
                    if discs, i == 0 || a.tracks[i - 1].disc ?? 1 != t.disc ?? 1 {
                        Text("Disque \(t.disc ?? 1)").font(.subheadline.weight(.semibold)).foregroundStyle(Color.soft).padding(.top, 12).padding(.bottom, 4)
                    }
                    TrackRow(track: t, number: t.track ?? i + 1, hides: a.artist) { Everything.shared.player.play(ids, from: source, at: i) }.contextMenu { Menus.track(t) }
                }
            } else { Gone() }
        }
        .toolbar { if let a = album { More { Menus.list(a.tracks.map { $0.id }, kept: .album(key), name: a.title) } } }
    }
}

/// Le bouton « … » en haut à droite.
private struct More<Items: View>: ToolbarContent {
    @ViewBuilder let items: () -> Items
    var body: some ToolbarContent {
        ToolbarItem(placement: .navigationBarTrailing) {
            Menu(content: items) { Image(systemName: "ellipsis").font(.body.weight(.semibold)).frame(width: 32, height: 32) }.accessibilityLabel("Plus d’actions")
        }
    }
}

private struct Gone: View {
    var body: some View { Empty(icon: "questionmark", title: "Plus là", text: "Ceci n’est plus dans la bibliothèque de ton PC.") }
}

struct ArtistScreen: View {
    let key: String
    @EnvironmentObject private var store: Store

    var body: some View {
        let artist = store.index.artistByKey[key]
        Page(picture: artist?.picture) {
            if let a = artist {
                let tracks = Index.sort(a.tracks, .artist)
                let ids = tracks.map { $0.id }, source = Source(kind: .artist, id: key, name: a.name)
                VStack(spacing: 14) {
                    Cover(picture: a.picture, radius: 74).frame(width: 148, height: 148).shadow(color: .black.opacity(0.45), radius: 20, y: 14)
                    Text(a.name).font(.title.weight(.semibold)).tracking(-0.7).multilineTextAlignment(.center).accessibilityAddTraits(.isHeader)
                    Text([a.albums.isEmpty ? nil : count(a.albums.count, "album"), count(a.tracks.count, "titre")].compactMap { $0 }.joined(separator: " · ")).font(.subheadline).foregroundStyle(Color.soft)
                }
                .frame(maxWidth: .infinity).padding(.top, 6).padding(.bottom, 18)
                HStack(spacing: 10) {
                    Wide(title: "Tout lire", icon: "play.fill", pearl: true) { Everything.shared.player.play(ids, from: source, shuffle: false) }
                    Wide(title: "Aléatoire", icon: "shuffle") { Everything.shared.player.play(ids, from: source, shuffle: true) }
                }
                if !a.albums.isEmpty {
                    Heading("Albums")
                    LazyVGrid(columns: twoColumns, spacing: 20) { ForEach(a.albums) { AlbumCard(album: $0) } }
                }
                Heading("Titres")
                ForEach(Array(tracks.enumerated()), id: \.element.id) { i, t in
                    TrackRow(track: t) { Everything.shared.player.play(ids, from: source, at: i) }.contextMenu { Menus.track(t) }
                }
            } else { Gone() }
        }
    }
}

struct FavoritesScreen: View {
    @EnvironmentObject private var store: Store
    var body: some View {
        Page(picture: store.liked.first?.picture) {
            Title("Favoris").padding(.bottom, 16)
            FavoritesList(tracks: store.liked)
        }
    }
}

struct PlaylistScreen: View {
    let id: Int
    @EnvironmentObject private var store: Store
    @EnvironmentObject private var nav: Nav
    @State private var editing = false

    var body: some View {
        let list = store.playlists.first { $0.id == id }
        let tracks = list.map { store.tracks($0.tracks) } ?? []
        Page(picture: tracks.first?.picture) {
            if let list {
                let ids = tracks.map { $0.id }, source = Source(kind: .playlist, id: String(id), name: list.name)
                Head(title: list.name) { Mosaic(pictures: tracks.prefix(40).map { $0.picture }, radius: 26) } under: {
                    Text(count(ids.count, "titre")).font(.subheadline).foregroundStyle(Color.soft)
                    if !ids.isEmpty { Text(total(tracks.reduce(0) { $0 + $1.duration })).font(.subheadline).foregroundStyle(Color.soft) }
                }
                if ids.isEmpty {
                    Empty(icon: "plus", title: "Encore vide", text: "Appuie longtemps sur un morceau ou un album, puis « Ajouter à une playlist ».")
                } else {
                    Actions(ids: ids, source: source, kept: .playlist(id)).padding(.bottom, 14)
                    // Le même morceau peut y être deux fois : c'est la place qui compte.
                    ForEach(Array(tracks.enumerated()), id: \.offset) { i, t in
                        TrackRow(track: t) { Everything.shared.player.play(ids, from: source, at: i) }.contextMenu { Menus.track(t, in: list, at: i) }
                    }
                }
            } else { Gone() }
        }
        .toolbar {
            if let list {
                More {
                    if !tracks.isEmpty {
                        Menus.list(list.tracks, kept: .playlist(id), name: list.name)
                        Button { editing = true } label: { Label("Ranger", systemImage: "arrow.up.arrow.down") }
                    }
                    Button { nav.ask = .rename(id, list.name) } label: { Label("Renommer", systemImage: "pencil") }
                    Button(role: .destructive) { nav.ask = .delete(id, list.name) } label: { Label("Supprimer", systemImage: "trash") }
                }
            }
        }
        .sheet(isPresented: $editing) {
            if let list {
                Arrange(title: list.name, rows: tracks.enumerated().map { .init(id: $0, track: $1) }) { from, to in
                    store.fill(id, moved(tracks.map { $0.id }, from, to))
                } remove: { i in
                    var t = tracks.map { $0.id }
                    t.remove(at: i)
                    store.fill(id, t)
                }
            }
        }
    }
}

func moved<T>(_ list: [T], _ from: Int, _ to: Int) -> [T] {
    var a = list
    a.insert(a.remove(at: from), at: to)
    return a
}
