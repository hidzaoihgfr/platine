import SwiftUI

/// Le grand lecteur. Il se referme en le tirant vers le bas.
struct PlayerScreen: View {
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var store: Store
    @EnvironmentObject private var nav: Nav
    @State private var drag: CGFloat = 0

    var body: some View {
        GeometryReader { g in
            if let t = player.current {
                let side = min(g.size.width - 60, g.size.height * 0.44, 420)
                VStack(spacing: 0) {
                    HStack {
                        Round(icon: "chevron.down", label: "Fermer le lecteur") { close() }
                        VStack(spacing: 1) {
                            Text("Lecture en cours").font(.callout.weight(.semibold))
                            if let s = player.queue.source { Text(s.name).font(.footnote).foregroundStyle(.white.opacity(0.7)).lineLimit(1) }
                        }
                        .frame(maxWidth: .infinity)
                        .accessibilityElement(children: .combine)
                        Menu { Menus.track(t) } label: { RoundFace(icon: "ellipsis") }.accessibilityLabel("Plus d’actions")
                    }
                    Spacer(minLength: 14)
                    Cover(picture: t.picture, radius: 34)
                        .frame(width: side, height: side)
                        .shadow(color: .black.opacity(0.5), radius: 34, y: 24)
                        .scaleEffect(player.playing ? 1 : 0.93)
                        .animation(.spring(response: 0.5, dampingFraction: 0.75), value: player.playing)
                        .id(t.picture)
                        .transition(.opacity)
                    Spacer(minLength: 18)
                    controls(t)
                    Spacer(minLength: 14)
                    following
                }
                .padding(.horizontal, 24)
                .padding(.top, 8)
                .padding(.bottom, g.safeAreaInsets.bottom > 0 ? 4 : 16)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background { Silk(picture: player.current?.picture, whole: true) }
        .contentShape(Rectangle())
        .offset(y: drag)
        .gesture(
            DragGesture(minimumDistance: 16)
                .onChanged { drag = max(0, $0.translation.height) }
                .onEnded { e in
                    if e.translation.height > 130 || e.predictedEndTranslation.height > 380 { close() } else {
                        withAnimation(.spring(response: 0.35, dampingFraction: 0.85)) { drag = 0 }
                    }
                }
        )
        .sheet(isPresented: $nav.queueOpen) { QueueSheet().foregroundStyle(.white) }
        .accessibilityAction(.escape) { close() }
        .accessibilityIdentifier("grand lecteur")
    }

    private func close() { withAnimation(.spring(response: 0.4, dampingFraction: 0.9)) { nav.playerOpen = false } }

    private func controls(_ t: Track) -> some View {
        VStack(spacing: 14) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(t.title).font(.title.weight(.semibold)).tracking(-0.7).lineLimit(1).minimumScaleFactor(0.65)
                    Text(artistName(t.artist)).font(.body).foregroundStyle(.white.opacity(0.82)).lineLimit(1)
                }
                Spacer(minLength: 0)
                Heart(id: t.id, on: store.isLiked(t.id))
            }
            SeekBar(time: player.time) { player.seek($0) }
            HStack {
                small("shuffle", player.queue.order == nil ? "Mélanger" : "Arrêter le mélange", on: player.queue.order != nil) { player.toggleShuffle() }
                Spacer()
                step("backward.end.fill", "Précédent") { player.previous() }
                Spacer()
                PlayButton(size: 72, icon: 28, pearl: true)
                Spacer()
                step("forward.end.fill", "Suivant") { player.next() }
                Spacer()
                small(player.queue.loop == .one ? "repeat.1" : "repeat", player.queue.loop == .off ? "Répéter la file" : player.queue.loop == .all ? "Répéter ce morceau" : "Ne plus répéter", on: player.queue.loop != .off) { player.cycleRepeat() }
            }
        }
        .padding(.horizontal, 20).padding(.top, 20).padding(.bottom, 16)
        .glass(32)
    }

    private func step(_ icon: String, _ label: String, _ f: @escaping () -> Void) -> some View {
        Button(action: f) { Image(systemName: icon).font(.system(size: 25)).frame(width: 50, height: 50).contentShape(Rectangle()) }
            .buttonStyle(Press(scale: 0.85)).accessibilityLabel(label)
    }
    private func small(_ icon: String, _ label: String, on: Bool, _ f: @escaping () -> Void) -> some View {
        Button { Touch.light(); f() } label: {
            Image(systemName: icon).font(.system(size: 17, weight: .semibold)).foregroundStyle(on ? .white : .white.opacity(0.62)).frame(width: 44, height: 44)
                .overlay(alignment: .bottom) { if on { Circle().fill(.white).frame(width: 4, height: 4).padding(.bottom, 5) } }
                .contentShape(Rectangle())
        }
        .buttonStyle(Press(scale: 0.85)).accessibilityLabel(label)
    }

    private var following: some View {
        let next = player.queue.upcoming.first.flatMap { store.index.byId[$0.id] }
        return Button { nav.queueOpen = true } label: {
            HStack(spacing: 12) {
                Image(systemName: "text.line.first.and.arrowtriangle.forward").font(.callout.weight(.semibold))
                Text(next.map { "À suivre : \($0.title)" } ?? "Rien après ce morceau").font(.callout.weight(.medium)).lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 18).frame(minHeight: 52)
            .contentShape(Rectangle())
            .glass(20)
        }
        .buttonStyle(Press(scale: 0.985))
        .accessibilityIdentifier("à suivre")
    }
}

private struct Heart: View {
    let id: Int
    let on: Bool
    var body: some View {
        Button {
            Touch.light()
            Everything.shared.store.toggle(id)
        } label: {
            Image(systemName: on ? "heart.fill" : "heart").font(.system(size: 20, weight: .semibold)).frame(width: 46, height: 46)
                .background { Circle().fill(.white.opacity(0.09)).overlay { Circle().strokeBorder(.white.opacity(0.16), lineWidth: 1) } }
                .scaleEffect(on ? 1 : 0.96)
                .animation(.spring(response: 0.3, dampingFraction: 0.5), value: on)
        }
        .buttonStyle(Press(scale: 0.85))
        .accessibilityLabel(on ? "Retirer des favoris" : "Ajouter aux favoris")
    }
}

/// La barre du temps. On l'attrape n'importe où.
private struct SeekBar: View {
    @ObservedObject var time: PlayTime
    let seek: (Double) -> Void
    @State private var held: Double?

    var body: some View {
        let long = max(time.duration, 0.1), at = held ?? min(time.position, long)
        VStack(spacing: 3) {
            GeometryReader { g in
                let x = g.size.width * CGFloat(at / long)
                ZStack(alignment: .leading) {
                    Capsule().fill(.white.opacity(0.2)).frame(height: 6)
                    Capsule().fill(.white).frame(width: max(6, x), height: 6)
                    Circle().fill(.white).frame(width: held == nil ? 14 : 22, height: held == nil ? 14 : 22).shadow(color: .black.opacity(0.35), radius: 4)
                        .position(x: min(max(x, 7), g.size.width - 7), y: g.size.height / 2)
                        .animation(.spring(response: 0.25, dampingFraction: 0.7), value: held == nil)
                }
                .frame(maxHeight: .infinity)
                .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { held = long * Double(min(max($0.location.x / g.size.width, 0), 1)) }
                        .onEnded { _ in
                            if let held { seek(held) }
                            held = nil
                        }
                )
            }
            .frame(height: 30)
            HStack {
                Text(clock(at))
                Spacer()
                Text(length(time.duration))
            }
            .font(.footnote).monospacedDigit().foregroundStyle(.white.opacity(0.78))
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Position dans le morceau")
        .accessibilityValue("\(clock(at)) sur \(length(time.duration))")
        .accessibilityAdjustableAction { seek(at + ($0 == .increment ? 10 : -10)) }
        .accessibilityIdentifier("position")
    }
}

// MARK: Petites fenêtres

/// Une petite fenêtre en verre sombre.
private struct Dark: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 16.4, *) {
            content.presentationBackground { ZStack { Rectangle().fill(.ultraThinMaterial); Color.night.opacity(0.72) } }.presentationCornerRadius(32)
        } else { content.background(Color.night.ignoresSafeArea()) }
    }
}

/// Range des morceaux : on les glisse par la poignée, on les retire par la gauche.
struct Arrange: View {
    struct Row: Identifiable {
        let id: Int
        let track: Track
    }
    let title: String
    let rows: [Row]
    let move: (Int, Int) -> Void
    let remove: (Int) -> Void
    var play: ((Int) -> Void)?
    var clear: (() -> Void)?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(title).font(.title2.weight(.semibold)).tracking(-0.5).lineLimit(1).accessibilityAddTraits(.isHeader)
                Spacer()
                if let clear, !rows.isEmpty { Button("Vider", action: clear).font(.callout.weight(.medium)).foregroundStyle(Color.soft).padding(.trailing, 8) }
                Round(icon: "xmark", label: "Fermer", size: 38) { dismiss() }
            }
            .padding(.horizontal, 20).padding(.top, 20).padding(.bottom, 8)
            if rows.isEmpty {
                Empty(icon: "text.append", title: "Rien ensuite", text: "Appuie longtemps sur un morceau ou un album, puis « Ajouter à la file d’attente ».")
                Spacer()
            } else {
                List {
                    ForEach(rows) { r in
                        HStack(spacing: 12) {
                            Cover(picture: r.track.picture, small: true, radius: 11).frame(width: 44, height: 44)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(r.track.title).font(.callout.weight(.medium)).lineLimit(1)
                                Text(artistName(r.track.artist)).font(.footnote).foregroundStyle(Color.soft).lineLimit(1)
                            }
                            Spacer(minLength: 0)
                        }
                        .contentShape(Rectangle())
                        .onTapGesture { play?(r.id) }
                        .accessibilityElement(children: .combine)
                        .listRowBackground(Color.clear)
                        .listRowSeparatorTint(.white.opacity(0.08))
                    }
                    // iOS compte la place d'arrivée avant d'avoir retiré la ligne.
                    .onMove { from, to in if let f = from.first { move(f, to > f ? to - 1 : to) } }
                    .onDelete { $0.first.map(remove) }
                }
                .listStyle(.plain)
                .scrollContentBackground(.hidden)
                .environment(\.editMode, .constant(.active))
            }
        }
        .modifier(Dark())
    }
}

struct QueueSheet: View {
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var store: Store

    var body: some View {
        let from = player.queue.at + 1
        let next = Array(player.queue.upcoming)
        Arrange(title: "À suivre", rows: next.compactMap { e in store.index.byId[e.id].map { .init(id: e.key, track: $0) } }) { a, b in
            player.move(from: from + a, to: from + b)
        } remove: { i in
            if next.indices.contains(i) { player.remove(next[i].key) }
        } play: { key in
            player.jump(key)
        } clear: {
            player.clear()
        }
        .presentationDetents([.medium, .large])
    }
}

/// Choisir une playlist pour des morceaux.
private struct AddSheet: View {
    let ids: [Int]
    @EnvironmentObject private var store: Store
    @EnvironmentObject private var nav: Nav

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text("Ajouter à une playlist").font(.title2.weight(.semibold)).tracking(-0.5).accessibilityAddTraits(.isHeader)
                Spacer()
                Round(icon: "xmark", label: "Fermer", size: 38) { nav.adding = nil }
            }
            .padding(.vertical, 20)
            ScrollView {
                LazyVStack(spacing: 0) {
                    Wide(title: "Nouvelle playlist", icon: "plus") {
                        nav.adding = nil
                        nav.ask = .create(ids)
                    }
                    .padding(.bottom, 8)
                    ForEach(store.playlists) { l in
                        Button {
                            store.add(ids, to: l)
                            nav.adding = nil
                        } label: {
                            HStack(spacing: 14) {
                                Mosaic(pictures: store.tracks(Array(l.tracks.prefix(40))).map { $0.picture }, radius: 14).frame(width: 50, height: 50)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(l.name).font(.callout.weight(.semibold)).lineLimit(1)
                                    Text(count(l.tracks.count, "titre")).font(.subheadline).foregroundStyle(Color.soft)
                                }
                                Spacer(minLength: 0)
                            }
                            .frame(minHeight: 64).contentShape(Rectangle())
                        }
                        .buttonStyle(Press(scale: 0.985))
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .padding(.horizontal, 20)
        .presentationDetents([.medium, .large])
        .modifier(Dark())
    }
}

/// Les questions posées avant d'agir.
struct Asks: ViewModifier {
    @EnvironmentObject private var nav: Nav
    @State private var name = ""

    private var all: Everything { .shared }
    private func open(_ match: @escaping (Nav.Ask) -> Bool) -> Binding<Bool> {
        Binding(get: { nav.ask.map(match) ?? false }, set: { if !$0 { nav.ask = nil } })
    }

    func body(content: Content) -> some View {
        content
            .sheet(isPresented: Binding(get: { nav.adding != nil }, set: { if !$0 { nav.adding = nil } })) { AddSheet(ids: nav.adding ?? []).foregroundStyle(.white) }
            .alert("Nouvelle playlist", isPresented: open { if case .create = $0 { return true } else { return false } }, presenting: nav.ask) { ask in
                TextField("Nom", text: $name)
                Button("Créer") {
                    if case let .create(ids) = ask, let id = all.store.create(name, ids) {
                        if ids.isEmpty { nav.go(.playlist(id)) } else { all.notices.say("Ajouté à « \(name.trimmingCharacters(in: .whitespaces)) »") }
                    }
                }
                Button("Annuler", role: .cancel) {}
            }
            .alert("Renommer la playlist", isPresented: open { if case .rename = $0 { return true } else { return false } }, presenting: nav.ask) { ask in
                TextField("Nom", text: $name)
                Button("Renommer") { if case let .rename(id, _) = ask { all.store.rename(id, name) } }
                Button("Annuler", role: .cancel) {}
            }
            .alert("Supprimer cette playlist ?", isPresented: open { if case .delete = $0 { return true } else { return false } }, presenting: nav.ask) { ask in
                Button("Supprimer", role: .destructive) {
                    guard case let .delete(id, _) = ask else { return }
                    all.store.delete(id)
                    for (t, p) in nav.paths { nav.paths[t] = p.filter { $0 != .playlist(id) } }
                }
                Button("Annuler", role: .cancel) {}
            } message: { ask in
                if case let .delete(_, name) = ask { Text("« \(name) » disparaîtra aussi du PC. Tes morceaux restent.") }
            }
            .alert("Retirer de l’iPhone ?", isPresented: open { if case .drop = $0 { return true } else { return false } }, presenting: nav.ask) { ask in
                Button("Retirer", role: .destructive) { if case let .drop(k, _) = ask { all.downloads.drop(k) } }
                Button("Annuler", role: .cancel) {}
            } message: { ask in
                if case let .drop(_, name) = ask { Text("« \(name) » reste sur ton PC.") }
            }
            .alert("Oublier ce PC ?", isPresented: open { $0 == .forget }) {
                Button("Oublier", role: .destructive) {
                    all.player.pause()
                    nav.playerOpen = false
                    all.link.forget()
                }
                Button("Annuler", role: .cancel) {}
            } message: { Text("Pour revenir, il faudra scanner un nouveau code.") }
            .onChange(of: nav.ask) { ask in
                switch ask {
                case let .rename(_, old): name = old
                case .create: name = ""
                default: break
                }
            }
    }
}
