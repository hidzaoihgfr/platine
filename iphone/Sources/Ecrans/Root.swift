import SwiftUI

struct Root: View {
    @EnvironmentObject private var link: Link
    @EnvironmentObject private var nav: Nav
    @EnvironmentObject private var player: Player

    var body: some View {
        ZStack {
            if link.pc == nil {
                Welcome().transition(.opacity)
            } else {
                // Chaque onglet reste où on l'a laissé. Leur barre est la nôtre, plus bas.
                TabView(selection: $nav.tab) {
                    ForEach(Nav.Tab.allCases, id: \.self) { t in Stack(tab: t).toolbar(.hidden, for: .tabBar).tag(t) }
                }
                .ignoresSafeArea(.keyboard)
                .accessibilityHidden(nav.playerOpen)
                Bars().accessibilityHidden(nav.playerOpen)
                if nav.playerOpen, player.current != nil {
                    PlayerScreen().transition(.move(edge: .bottom)).zIndex(2)
                }
            }
            NoticeView().zIndex(3)
        }
        .background(Color.night.ignoresSafeArea())
        .foregroundStyle(.white)
        .animation(.easeInOut(duration: 0.35), value: link.pc == nil)
        .modifier(Asks())
        .sheet(item: $nav.invitation) { i in
            Pairing(invitation: i, code: i.code).foregroundStyle(.white)
        }
    }
}

extension Invitation: Identifiable { var id: String { code } }

private struct Stack: View {
    let tab: Nav.Tab
    @EnvironmentObject private var nav: Nav

    var body: some View {
        NavigationStack(path: Binding(get: { nav.paths[tab] ?? [] }, set: { nav.paths[tab] = $0 })) {
            Group {
                switch tab {
                case .music: MusicScreen()
                case .search: SearchScreen()
                case .downloads: DownloadsScreen()
                case .pc: PcScreen()
                }
            }
            .toolbar(.hidden, for: .navigationBar, .tabBar)
            .navigationDestination(for: Nav.Page.self) { p in
                Group {
                    switch p {
                    case let .album(key): AlbumScreen(key: key)
                    case let .artist(key): ArtistScreen(key: key)
                    case let .playlist(id): PlaylistScreen(id: id)
                    case .favorites: FavoritesScreen()
                    }
                }
                .navigationBarTitleDisplayMode(.inline)
                .toolbarBackground(.hidden, for: .navigationBar)
                .toolbar(.hidden, for: .tabBar)
            }
        }
    }
}

/// La hauteur que le lecteur et les onglets prennent en bas.
@MainActor
func barsHeight(_ player: Player) -> CGFloat { player.current == nil ? 78 : 146 }

/// Une page qui défile.
struct Page<Content: View>: View {
    var picture: String?
    var refresh = false
    @ViewBuilder let content: () -> Content
    @EnvironmentObject private var player: Player

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0, content: content).padding(.horizontal, 20)
        }
        .scrollIndicators(.hidden)
        .scrollDismissesKeyboard(.immediately)
        .safeAreaInset(edge: .bottom, spacing: 0) { Color.clear.frame(height: barsHeight(player)) }
        .modifier(Refresh(on: refresh))
        .background { Silk(picture: picture) }
        .overlay { Veils(top: picture == nil ? 0.85 : 0.25, bars: barsHeight(player)) }
    }
}

/// Le haut et le bas de la page s'assombrissent : l'heure reste lisible, et ce qui passe derrière les barres s'efface.
private struct Veils: View {
    let top: Double
    let bars: CGFloat

    var body: some View {
        GeometryReader { g in
            let up = g.safeAreaInsets.top, down = g.safeAreaInsets.bottom
            LinearGradient(colors: [Color.night.opacity(top), Color.night.opacity(0)], startPoint: .top, endPoint: .bottom)
                .frame(height: up + 12).offset(y: -up)
            LinearGradient(stops: [.init(color: Color.night.opacity(0), location: 0), .init(color: Color.night.opacity(0.62), location: 0.6), .init(color: Color.night.opacity(0.85), location: 1)], startPoint: .top, endPoint: .bottom)
                .frame(height: bars * 0.9 + down).offset(y: g.size.height - bars * 0.9)
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Tirer la page vers le bas va voir ce qui est nouveau sur le PC.
private struct Refresh: ViewModifier {
    let on: Bool
    func body(content: Content) -> some View {
        if on { content.refreshable { await Everything.shared.store.refresh() } } else { content }
    }
}

struct Title: View {
    let text: String
    init(_ text: String) { self.text = text }
    var body: some View {
        Text(text).font(.system(.largeTitle, weight: .semibold)).tracking(-0.9).lineLimit(1).minimumScaleFactor(0.7)
            .accessibilityAddTraits(.isHeader)
            .padding(.top, 22)
    }
}
struct Heading: View {
    let text: String
    init(_ text: String) { self.text = text }
    var body: some View {
        Text(text).font(.title3.weight(.semibold)).tracking(-0.3).accessibilityAddTraits(.isHeader).padding(.top, 22).padding(.bottom, 10).padding(.horizontal, 4)
    }
}

/// Rien à montrer, et pourquoi.
struct Empty: View {
    let icon: String
    let title: String
    let text: String
    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: icon).font(.system(size: 34, weight: .light)).foregroundStyle(Color.soft).frame(width: 84, height: 84).glass(26)
            Text(title).font(.title3.weight(.semibold)).padding(.top, 8)
            Text(text).font(.callout).foregroundStyle(Color.soft).multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 70)
        .padding(.horizontal, 18)
        .accessibilityElement(children: .combine)
    }
}

// MARK: En bas

private struct Bars: View {
    @EnvironmentObject private var player: Player

    var body: some View {
        GeometryReader { g in
            VStack(spacing: 8) {
                Spacer(minLength: 0)
                if player.current != nil { MiniPlayer().transition(.move(edge: .bottom).combined(with: .opacity)) }
                TabBar()
            }
            .padding(.horizontal, 14)
            // Un peu plus bas que la marge d'iOS, comme ses propres barres.
            .padding(.bottom, g.safeAreaInsets.bottom > 0 ? -10 : 8)
            .animation(.spring(response: 0.4, dampingFraction: 0.85), value: player.current == nil)
        }
        .ignoresSafeArea(.keyboard)
    }
}

private struct TabBar: View {
    @EnvironmentObject private var nav: Nav
    @EnvironmentObject private var store: Store
    @Namespace private var space

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Nav.Tab.allCases, id: \.self) { t in
                let on = nav.tab == t
                Button {
                    Touch.light()
                    withAnimation(.spring(response: 0.32, dampingFraction: 0.8)) { nav.open(t) }
                } label: {
                    VStack(spacing: 4) {
                        Image(systemName: t.icon).font(.system(size: 18, weight: .medium)).frame(height: 22)
                            // Un point : il y a quelque chose à voir là.
                            .overlay(alignment: .topTrailing) { if t == .pc, store.next != nil || Signature.isShort { Circle().fill(.white).frame(width: 7, height: 7).offset(x: 6, y: -1) } }
                        Text(t.name).font(.system(size: 11, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.8)
                    }
                    .foregroundStyle(on ? .white : Color.soft)
                    .frame(maxWidth: .infinity, minHeight: 54)
                    .background {
                        if on {
                            Capsule(style: .continuous).fill(.white.opacity(0.15))
                                .overlay { Capsule(style: .continuous).strokeBorder(LinearGradient.rim.opacity(0.8), lineWidth: 1) }
                                .matchedGeometryEffect(id: "onglet", in: space)
                        }
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(4)
        .glassCapsule(floating: true)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Onglets")
    }
}

struct MiniPlayer: View {
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var nav: Nav

    var body: some View {
        if let t = player.current {
            HStack(spacing: 12) {
                Cover(picture: t.picture, small: true, radius: 12).frame(width: 46, height: 46)
                VStack(alignment: .leading, spacing: 2) {
                    Text(t.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                    Text(artistName(t.artist)).font(.footnote).foregroundStyle(Color.soft).lineLimit(1)
                }
                Spacer(minLength: 0)
                PlayButton(size: 46, icon: 21)
            }
            .padding(.leading, 7)
            .padding(.trailing, 6)
            .frame(height: 60)
            .contentShape(Rectangle())
            .glass(20, floating: true)
            .onTapGesture { open() }
            .gesture(DragGesture(minimumDistance: 14).onEnded { if $0.translation.height < -20 { open() } })
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Lecture en cours : \(t.title)")
            .accessibilityAction(named: "Ouvrir le lecteur") { open() }
            .accessibilityIdentifier("petit lecteur")
            #if DEBUG
            .accessibilityValue(player.history)
            #endif
        }
    }
    private func open() { withAnimation(.spring(response: 0.42, dampingFraction: 0.88)) { nav.playerOpen = true } }
}

/// Lire ou mettre en pause. Un anneau tourne quand le son se fait attendre.
struct PlayButton: View {
    let size: CGFloat
    let icon: CGFloat
    var pearl = false
    @EnvironmentObject private var player: Player

    var body: some View {
        Button { player.toggle() } label: {
            ZStack {
                if pearl { Circle().fill(LinearGradient.pearl).shadow(color: .white.opacity(0.22), radius: 18, y: 6) }
                if player.playing && player.waiting {
                    ProgressView().controlSize(pearl ? .large : .regular).tint(pearl ? Color.ink : .white)
                } else {
                    Image(systemName: player.playing ? "pause.fill" : "play.fill").font(.system(size: icon, weight: .bold)).offset(x: player.playing ? 0 : icon * 0.08)
                }
            }
            .foregroundStyle(pearl ? Color.ink : .white)
            .frame(width: size, height: size)
            .contentShape(Circle())
        }
        .buttonStyle(Press(scale: 0.9))
        .accessibilityLabel(player.playing ? "Pause" : "Lire")
        .accessibilityIdentifier(pearl ? "lire grand" : "lire")
    }
}

private struct NoticeView: View {
    @EnvironmentObject private var notices: Notices
    @EnvironmentObject private var player: Player
    @EnvironmentObject private var link: Link

    var body: some View {
        VStack {
            Spacer()
            if let n = notices.now {
                HStack(spacing: 10) {
                    Image(systemName: n.bad ? "exclamationmark.circle" : "checkmark").font(.subheadline.weight(.bold)).foregroundStyle(n.bad ? Color.alert : .white)
                    Text(n.text).font(.subheadline.weight(.medium)).fixedSize(horizontal: false, vertical: true)
                }
                .padding(.horizontal, 16).padding(.vertical, 12)
                .glass(20, floating: true)
                .padding(.horizontal, 24)
                .padding(.bottom, link.pc == nil ? 20 : barsHeight(player) + 6)
                .onTapGesture { notices.close() }
                .transition(.move(edge: .bottom).combined(with: .opacity))
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("message")
            }
        }
        .animation(.spring(response: 0.38, dampingFraction: 0.85), value: notices.now)
    }
}
