import SwiftUI

struct SearchScreen: View {
    @EnvironmentObject private var store: Store
    @State private var text = ""
    @State private var found = Index.Found()
    @FocusState private var typing: Bool

    var body: some View {
        Page {
            Title("Recherche")
            HStack(spacing: 11) {
                Image(systemName: "magnifyingglass").font(.body.weight(.medium)).foregroundStyle(Color.soft)
                TextField("", text: $text, prompt: Text("Titre, album ou artiste").foregroundColor(Color.faint))
                    .focused($typing).submitLabel(.search).autocorrectionDisabled().textInputAutocapitalization(.never)
                    .accessibilityLabel("Chercher")
                if !text.isEmpty {
                    Button { text = ""; typing = true } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(Color.faint).frame(width: 36, height: 44) }.accessibilityLabel("Effacer")
                }
            }
            .padding(.leading, 16).padding(.trailing, text.isEmpty ? 16 : 6)
            .frame(height: 50)
            .glass(20)
            .contentShape(Rectangle())
            .onTapGesture { typing = true }
            .padding(.top, 14)
            results
        }
        .task(id: text) {
            // Attend la fin d'un mot tapé vite, puis cherche à part.
            if !text.isEmpty { try? await Task.sleep(nanoseconds: 90_000_000) }
            if Task.isCancelled { return }
            let index = store.index, query = text
            let f = await Task.detached(priority: .userInitiated) { index.search(query) }.value
            if !Task.isCancelled { found = f }
        }
    }

    @ViewBuilder private var results: some View {
        if text.trimmingCharacters(in: .whitespaces).isEmpty {
            Empty(icon: "magnifyingglass", title: "Cherche dans ta musique", text: "Sans te soucier des accents ni des majuscules.")
        } else if found.isEmpty {
            Empty(icon: "magnifyingglass", title: "Rien pour « \(text) »", text: "Essaie avec moins de mots.")
        } else {
            if !found.albums.isEmpty {
                Heading("Albums")
                group {
                    ForEach(found.albums.prefix(6)) { a in
                        LinkRow(page: .album(a.key), title: a.title, text: a.artist) { Cover(picture: a.picture, small: true, radius: 14) }
                            .contextMenu { Menus.list(a.tracks.map { $0.id }, kept: .album(a.key), name: a.title) }
                    }
                }
            }
            if !found.artists.isEmpty {
                Heading("Artistes")
                group { ForEach(found.artists.prefix(4)) { ArtistRow(artist: $0) } }
            }
            if !found.tracks.isEmpty {
                let list = Array(found.tracks.prefix(200)), ids = list.map { $0.id }
                Heading("Titres")
                ForEach(Array(list.enumerated()), id: \.element.id) { i, t in
                    TrackRow(track: t) {
                        typing = false
                        Everything.shared.player.play(ids, from: Source(kind: .search, name: "Recherche"), at: i)
                    }
                    .contextMenu { Menus.track(t) }
                }
            }
        }
    }

    private func group<C: View>(@ViewBuilder _ content: () -> C) -> some View {
        VStack(spacing: 0, content: content).padding(.horizontal, 14).padding(.vertical, 3).glass(24)
    }
}
