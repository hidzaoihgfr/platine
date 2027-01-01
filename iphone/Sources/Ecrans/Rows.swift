import SwiftUI

/// Une ligne pour un morceau, partout la même.
struct TrackRow: View {
    let track: Track
    /// Dans un album : son numéro à la place de la pochette.
    var number: Int?
    /// L'artiste ne se répète pas s'il est celui de l'album.
    var hides = ""
    let play: () -> Void
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var downloads: Downloads
    @EnvironmentObject private var link: Link

    var body: some View {
        let now = player.current?.id == track.id
        let here = downloads.has(track.id)
        let by = artistName(track.artist)
        Button { now ? player.toggle() : play() } label: {
            HStack(spacing: 13) {
                if let number {
                    Group {
                        if now { Image(systemName: player.playing ? "play.fill" : "pause.fill").font(.caption) } else { Text(String(number)).foregroundStyle(Color.faint).monospacedDigit() }
                    }
                    .font(.subheadline).frame(width: 24)
                } else {
                    Cover(picture: track.picture, small: true, radius: 12).frame(width: 48, height: 48)
                        .overlay { if now { RoundedRectangle(cornerRadius: 12, style: .continuous).fill(.black.opacity(0.45)).overlay(Image(systemName: player.playing ? "play.fill" : "pause.fill").font(.footnote)) } }
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(track.title).font(.callout.weight(now ? .semibold : .medium)).lineLimit(1)
                    if number == nil || by != hides { Text(by).font(.subheadline).foregroundStyle(Color.soft).lineLimit(1) }
                }
                Spacer(minLength: 0)
                if here { Image(systemName: "checkmark").font(.footnote.weight(.semibold)).foregroundStyle(Color.soft).accessibilityLabel("sur l’iPhone") }
                Text(length(track.duration)).font(.subheadline).monospacedDigit().foregroundStyle(Color.soft)
            }
            .padding(.horizontal, 12)
            .frame(minHeight: 56)
            .contentShape(Rectangle())
        }
        .buttonStyle(Press(scale: 0.985))
        .background { if now { Color.clear.glass(18) } }
        .padding(.horizontal, -8)
        // Loin du PC, ce qui n'est pas sur l'iPhone ne se lit pas : autant le voir avant.
        .opacity(here || link.state == .connected || link.state == .searching ? 1 : 0.42)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(now ? [.isButton, .isSelected] : .isButton)
    }
}

/// Une ligne qui mène à une page : album, artiste, playlist.
struct LinkRow<Art: View>: View {
    let page: Nav.Page
    let title: String
    let text: String
    @ViewBuilder let art: () -> Art

    var body: some View {
        NavigationLink(value: page) {
            HStack(spacing: 14) {
                art().frame(width: 52, height: 52)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.callout.weight(.semibold)).lineLimit(1)
                    Text(text).font(.subheadline).foregroundStyle(Color.soft).lineLimit(1)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(Color.faint)
            }
            .frame(minHeight: 66)
            .contentShape(Rectangle())
        }
        .buttonStyle(Press(scale: 0.985))
        .accessibilityElement(children: .combine)
    }
}

/// Un album ou un artiste de la grille.
struct AlbumCard: View {
    let album: Album
    var body: some View {
        NavigationLink(value: Nav.Page.album(album.key)) {
            VStack(alignment: .leading, spacing: 2) {
                Cover(picture: album.picture, radius: 24)
                Text(album.title).font(.callout.weight(.semibold)).lineLimit(1).padding(.top, 8).padding(.horizontal, 2)
                Text(album.artist).font(.subheadline).foregroundStyle(Color.soft).lineLimit(1).padding(.horizontal, 2)
            }
        }
        .buttonStyle(Press())
        .contextMenu { Menus.list(album.tracks.map { $0.id }, kept: .album(album.key), name: album.title) }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Album \(album.title), \(album.artist)")
        .accessibilityAddTraits(.isButton)
    }
}

let twoColumns = [GridItem(.flexible(), spacing: 16), GridItem(.flexible(), spacing: 16)]

/// Ce qu'un appui long propose.
@MainActor
enum Menus {
    private static var all: Everything { .shared }

    @ViewBuilder
    static func track(_ t: Track, in list: Playlist? = nil, at: Int? = nil) -> some View {
        let liked = all.store.isLiked(t.id)
        Button { all.player.enqueue([t.id], .next) } label: { Label("Lire ensuite", systemImage: "text.line.first.and.arrowtriangle.forward") }
        Button { all.player.enqueue([t.id], .end) } label: { Label("Ajouter à la file d’attente", systemImage: "text.append") }
        Button { all.store.toggle(t.id) } label: { Label(liked ? "Retirer des favoris" : "Ajouter aux favoris", systemImage: liked ? "heart.slash" : "heart") }
        Button { all.nav.adding = [t.id] } label: { Label("Ajouter à une playlist…", systemImage: "plus") }
        Divider()
        if all.store.index.albumByKey[t.albumKey] != nil {
            Button { all.nav.go(.album(t.albumKey)) } label: { Label("Voir l’album", systemImage: "square.stack") }
        }
        if let who = performers(t.artist).first {
            Button { all.nav.go(.artist(artistKey(who))) } label: { Label("Voir l’artiste", systemImage: "person") }
        }
        Divider()
        if let list, let at {
            Button(role: .destructive) { remove(at, from: list) } label: { Label("Retirer de la playlist", systemImage: "minus.circle") }
        }
        keep(.track(t.id), name: t.title, here: all.downloads.has(t.id))
    }

    @ViewBuilder
    static func list(_ ids: [Int], kept: Kept?, name: String) -> some View {
        Button { all.player.enqueue(ids, .next) } label: { Label("Lire ensuite", systemImage: "text.line.first.and.arrowtriangle.forward") }
        Button { all.player.enqueue(ids, .end) } label: { Label("Ajouter à la file d’attente", systemImage: "text.append") }
        Button { all.nav.adding = ids } label: { Label("Ajouter à une playlist…", systemImage: "plus") }
        if let kept { keep(kept, name: name, here: false) }
    }

    @ViewBuilder
    private static func keep(_ k: Kept, name: String, here: Bool) -> some View {
        if all.downloads.isKept(k) {
            Button(role: .destructive) { all.nav.ask = .drop(k, name) } label: { Label("Retirer de l’iPhone", systemImage: "iphone.slash") }
        } else if !here {
            Button { all.downloads.keep(k) } label: { Label("Télécharger", systemImage: "arrow.down.to.line") }
        }
    }

    private static func remove(_ at: Int, from list: Playlist) {
        var t = list.tracks
        guard t.indices.contains(at) else { return }
        t.remove(at: at)
        all.store.fill(list.id, t)
    }
}

/// « Tout lire », et le téléchargement à côté.
struct Actions: View {
    let ids: [Int]
    let source: Source
    let kept: Kept
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var downloads: Downloads
    @EnvironmentObject private var nav: Nav

    var body: some View {
        let mine = player.queue.source == source && player.current != nil
        let p = downloads.progress(kept), on = downloads.isKept(kept)
        HStack(spacing: 10) {
            Wide(title: mine && player.playing ? "Pause" : mine ? "Continuer" : "Tout lire", icon: mine && player.playing ? "pause.fill" : "play.fill", pearl: true) {
                mine ? player.toggle() : player.play(ids, from: source, shuffle: false)
            }
            Round(icon: "shuffle", label: "Lecture aléatoire", size: 48) { player.play(ids, from: source, shuffle: true) }
            Wide(title: !on ? "Télécharger" : p.isWhole ? "Téléchargé" : "\(p.done) sur \(p.total)", icon: on && p.isWhole ? "checkmark" : "arrow.down.to.line") {
                on ? (nav.ask = .drop(kept, source.name)) : downloads.keep(kept)
            }
        }
        .disabled(ids.isEmpty)
        .opacity(ids.isEmpty ? 0.5 : 1)
    }
}
