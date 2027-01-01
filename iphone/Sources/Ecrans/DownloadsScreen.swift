import SwiftUI

/// Ce qui marche partout, même sans réseau.
struct DownloadsScreen: View {
    @EnvironmentObject private var store: Store
    @EnvironmentObject private var downloads: Downloads
    @EnvironmentObject private var nav: Nav
    @EnvironmentObject private var link: Link

    /// Un album ou une playlist, prêts à être montrés. Les morceaux seuls forment un groupe à part.
    private struct Row: Identifiable {
        let id: Kept
        let title: String
        let text: String
        let pictures: [String?]
        let page: Nav.Page?
        let progress: Downloads.Progress
    }

    var body: some View {
        let rows = downloads.kept.compactMap(row)
        let coming = rows.filter { !$0.progress.isWhole }, here = rows.filter { $0.progress.isWhole }
        Page {
            Title("Téléchargés")
            Text("Cette musique marche partout, même sans réseau.").font(.callout).foregroundStyle(Color.soft).padding(.top, 8)
            if rows.isEmpty {
                Empty(icon: "arrow.down.to.line", title: "Rien pour l’instant", text: "Ouvre un album, une playlist ou tes favoris, puis touche « Télécharger ».")
            }
            ForEach(coming) { r in
                line(r) {
                    VStack(spacing: 12) {
                        face(r, text: r.progress.total == 0 ? "Plus aucun titre" : "\(doing), \(r.progress.done) sur \(count(r.progress.total, "titre"))")
                        GeometryReader { g in
                            Capsule().fill(.white.opacity(0.16))
                            Capsule().fill(Color(red: 0.93, green: 0.945, blue: 0.97)).frame(width: g.size.width * CGFloat(r.progress.done) / CGFloat(max(1, r.progress.total))).shadow(color: .white.opacity(0.5), radius: 7)
                        }
                        .frame(height: 6)
                        .animation(.easeOut(duration: 0.4), value: r.progress.done)
                    }
                    .padding(14)
                }
                .glass(24)
                .padding(.top, 14)
            }
            if !here.isEmpty {
                VStack(spacing: 0) {
                    ForEach(here) { r in
                        line(r) {
                            HStack {
                                face(r, text: "\(r.text) · \(weight(r.progress.size))")
                                Image(systemName: "checkmark").font(.subheadline.weight(.semibold)).foregroundStyle(Color.soft).accessibilityLabel("sur l’iPhone")
                            }
                            .frame(minHeight: 66)
                        }
                    }
                }
                .padding(.horizontal, 14).padding(.vertical, 4)
                .glass(24)
                .padding(.top, 14)
            }
            if downloads.size > 0 {
                HStack {
                    Text("Espace utilisé")
                    Spacer()
                    Text(weight(downloads.size)).monospacedDigit()
                }
                .font(.callout).padding(.horizontal, 4).padding(.top, 16)
            }
            if link.pass != nil {
                Toggle(isOn: $downloads.spends) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Télécharger aussi en 4G et 5G").font(.callout.weight(.medium))
                        Text("Sinon, les téléchargements attendent le Wi-Fi.").font(.subheadline).foregroundStyle(Color.soft)
                    }
                }
                .toggleStyle(Slide())
                .padding(.horizontal, 16).padding(.vertical, 12)
                .glass(24)
                .padding(.top, 18)
            }
        }
    }

    private var doing: String {
        switch downloads.waits {
        case nil: return "Téléchargement"
        case .pc: return "En attente du PC"
        case .network: return "En attente du réseau"
        case .wifi: return "En attente du Wi-Fi"
        }
    }

    private func face(_ r: Row, text: String) -> some View {
        HStack(spacing: 14) {
            Mosaic(pictures: r.pictures, radius: 14).frame(width: 50, height: 50)
            VStack(alignment: .leading, spacing: 2) {
                Text(r.title).font(.callout.weight(.semibold)).lineLimit(1)
                Text(text).font(.subheadline).foregroundStyle(Color.soft).lineLimit(1)
            }
            Spacer(minLength: 0)
        }
    }

    @ViewBuilder
    private func line<C: View>(_ r: Row, @ViewBuilder _ content: () -> C) -> some View {
        Button {
            if let p = r.page { nav.go(p) } else if case let .track(id) = r.id, let t = store.index.byId[id] { Everything.shared.player.play([t.id], from: Source(kind: .downloads, name: "Téléchargés"), at: 0) }
        } label: { content().contentShape(Rectangle()) }
            .buttonStyle(Press(scale: 0.985))
            .contextMenu { Button(role: .destructive) { nav.ask = .drop(r.id, r.title) } label: { Label("Retirer de l’iPhone", systemImage: "iphone.slash") } }
            .accessibilityElement(children: .combine)
    }

    private func row(_ k: Kept) -> Row? {
        let p = downloads.progress(k)
        switch k {
        case let .album(key):
            guard let a = store.index.albumByKey[key] else { return nil }
            return Row(id: k, title: a.title, text: a.artist, pictures: [a.picture], page: .album(key), progress: p)
        case let .playlist(id):
            guard let l = store.playlists.first(where: { $0.id == id }) else { return nil }
            return Row(id: k, title: l.name, text: "Playlist", pictures: store.tracks(Array(l.tracks.prefix(40))).map { $0.picture }, page: .playlist(id), progress: p)
        case .favorites:
            return Row(id: k, title: "Favoris", text: count(store.liked.count, "titre"), pictures: store.liked.prefix(40).map { $0.picture }, page: .favorites, progress: p)
        case let .track(id):
            guard let t = store.index.byId[id] else { return nil }
            return Row(id: k, title: t.title, text: artistName(t.artist), pictures: [t.picture], page: nil, progress: p)
        }
    }
}
