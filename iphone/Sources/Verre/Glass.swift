import SwiftUI
import UIKit

// Le verre de Pulse, sur la soie de GlassDesk. Tout est en noir et blanc : la couleur ne vient que des pochettes.

extension Color {
    static let night = Color(red: 0.024, green: 0.027, blue: 0.035)
    static let ink = Color(red: 0.039, green: 0.043, blue: 0.063)
    static let soft = Color(red: 0.725, green: 0.733, blue: 0.757)
    static let faint = Color(red: 0.604, green: 0.616, blue: 0.647)
    static let alert = Color(red: 1, green: 0.824, blue: 0.478)
}

extension LinearGradient {
    /// Le blanc nacré des boutons importants.
    static let pearl = LinearGradient(colors: [Color(red: 0.96, green: 0.965, blue: 0.98), Color(red: 0.804, green: 0.816, blue: 0.847)], startPoint: .top, endPoint: .bottom)
    /// Le reflet sur la plaque.
    static let sheen = LinearGradient(stops: [.init(color: .white.opacity(0.13), location: 0), .init(color: .white.opacity(0.035), location: 0.42), .init(color: .white.opacity(0.06), location: 1)], startPoint: UnitPoint(x: 0.25, y: 0), endPoint: UnitPoint(x: 0.75, y: 1))
    /// Le liseré : vif en haut à gauche, d'où vient la lumière, et un reste en face.
    static let rim = LinearGradient(stops: [.init(color: .white.opacity(0.58), location: 0), .init(color: .white.opacity(0.07), location: 0.38), .init(color: .white.opacity(0.06), location: 0.66), .init(color: .white.opacity(0.28), location: 1)], startPoint: UnitPoint(x: 0.2, y: 0), endPoint: UnitPoint(x: 0.8, y: 1))
}

#if DEBUG
/// Les essais regardent aussi l'allure d'avant iOS 26.
private let old = CommandLine.arguments.contains("--ancien")
#else
private let old = false
#endif

private struct Glass<S: InsettableShape>: ViewModifier {
    let shape: S
    let floating: Bool

    func body(content: Content) -> some View {
        if floating, !old, #available(iOS 26, *) {
            // Le vrai verre d'Apple, assombri, pour ce qui passe devant autre chose.
            content
                .glassEffect(.regular.tint(Color.ink.opacity(0.55)), in: shape)
                .overlay { shape.strokeBorder(LinearGradient.rim.opacity(0.6), lineWidth: 1).allowsHitTesting(false) }
                .shadow(color: .black.opacity(0.35), radius: 16, y: 10)
        } else {
            content
                .background {
                    if floating { shape.fill(.ultraThinMaterial) }
                    shape.fill(Color(red: 0.047, green: 0.051, blue: 0.063).opacity(floating ? 0.45 : 0.5))
                    shape.fill(LinearGradient.sheen)
                }
                .overlay { shape.strokeBorder(LinearGradient.rim, lineWidth: 1).allowsHitTesting(false) }
                .shadow(color: .black.opacity(floating ? 0.4 : 0.22), radius: floating ? 18 : 10, y: floating ? 12 : 6)
        }
    }
}

extension View {
    /// Une plaque de verre. `floating` : elle passe devant autre chose, et le trouble.
    func glass(_ radius: CGFloat = 24, floating: Bool = false) -> some View {
        modifier(Glass(shape: RoundedRectangle(cornerRadius: radius, style: .continuous), floating: floating))
    }
    func glassCapsule(floating: Bool = false) -> some View { modifier(Glass(shape: Capsule(style: .continuous), floating: floating)) }
    func glassCircle(floating: Bool = false) -> some View { modifier(Glass(shape: Circle(), floating: floating)) }
}

/// Tout ce qui se touche s'enfonce un peu.
struct Press: ButtonStyle {
    var scale = 0.97
    func makeBody(configuration c: Configuration) -> some View {
        c.label
            .scaleEffect(c.isPressed ? scale : 1)
            .opacity(c.isPressed ? 0.85 : 1)
            .animation(.spring(response: 0.25, dampingFraction: 0.7), value: c.isPressed)
    }
}

/// Un bouton large : nacré pour l'action principale, en verre pour les autres.
struct Wide: View {
    let title: String
    var icon: String?
    var pearl = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 9) {
                if let icon { Image(systemName: icon).font(.subheadline.weight(.bold)) }
                Text(title).font(.callout.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.8)
            }
            .frame(maxWidth: .infinity, minHeight: 48)
            .padding(.horizontal, 12)
            .foregroundStyle(pearl ? Color.ink : .white)
            .modifier(Face(pearl: pearl))
            .contentShape(Rectangle())
        }
        .buttonStyle(Press())
    }
}

private struct Face: ViewModifier {
    let pearl: Bool
    func body(content: Content) -> some View {
        if pearl {
            content.background { RoundedRectangle(cornerRadius: 18, style: .continuous).fill(LinearGradient.pearl).shadow(color: .white.opacity(0.18), radius: 14, y: 6) }
        } else { content.glass(18) }
    }
}

/// Un interrupteur, comme sur le PC : nacré quand il est mis.
struct Slide: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        let on = configuration.isOn
        Button { configuration.isOn.toggle() } label: {
            HStack(spacing: 14) {
                configuration.label.multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                Capsule()
                    .fill(on ? AnyShapeStyle(LinearGradient.pearl) : AnyShapeStyle(Color.white.opacity(0.12)))
                    .overlay { Capsule().strokeBorder(.white.opacity(0.2), lineWidth: 1) }
                    .overlay(alignment: on ? .trailing : .leading) { Circle().fill(on ? Color.ink : Color.soft).padding(4) }
                    .frame(width: 51, height: 31)
                    .animation(.spring(response: 0.3, dampingFraction: 0.85), value: on)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(Press(scale: 0.99))
        .accessibilityRepresentation { Toggle(isOn: configuration.$isOn) { configuration.label } }
    }
}

/// Un bouton rond, en verre.
struct Round: View {
    let icon: String
    let label: String
    var size: CGFloat = 44
    let action: () -> Void

    var body: some View {
        Button(action: action) { RoundFace(icon: icon, size: size) }
            .buttonStyle(Press(scale: 0.92))
            .accessibilityLabel(label)
    }
}
struct RoundFace: View {
    let icon: String
    var size: CGFloat = 44
    var body: some View {
        Image(systemName: icon)
            .font(.system(size: size * 0.4, weight: .semibold))
            .frame(width: size, height: size)
            .glassCircle()
            .contentShape(Circle())
    }
}

@MainActor
enum Touch {
    static func light() { UIImpactFeedbackGenerator(style: .light).impactOccurred() }
    static func done() { UINotificationFeedbackGenerator().notificationOccurred(.success) }
}

/// La soie, derrière tout. Avec une pochette, elle en prend la couleur.
struct Silk: View {
    var picture: String?
    /// La couleur descend jusqu'en bas, ou s'éteint en chemin.
    var whole = false

    var body: some View {
        ZStack {
            Color.night
            GeometryReader { g in
                Image("Soie").resizable().scaledToFill().frame(width: g.size.width, height: g.size.height).clipped()
            }
            LinearGradient(colors: [Color.night.opacity(0.5), Color.night.opacity(0.72)], startPoint: .top, endPoint: .bottom)
            if let picture { Glow(picture: picture, whole: whole) }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
    }
}

/// La pochette, floue et très agrandie : l'ambiance suit la musique.
private struct Glow: View {
    let picture: String
    let whole: Bool
    @EnvironmentObject private var covers: Covers
    @State private var image: UIImage?

    var body: some View {
        GeometryReader { g in
            if let image {
                Image(uiImage: image).resizable().interpolation(.high)
                    .frame(width: g.size.width, height: whole ? g.size.height : min(g.size.height, 560))
                    .overlay(Color.night.opacity(0.42))
                    .mask(LinearGradient(stops: [.init(color: .black, location: whole ? 1 : 0.25), .init(color: whole ? .black : .clear, location: 1)], startPoint: .top, endPoint: .bottom))
                    .transition(.opacity)
            }
        }
        .task(id: picture) {
            let i = await covers.glow(picture)
            withAnimation(.easeOut(duration: image == nil ? 0.35 : 0.8)) { image = i }
        }
    }
}

/// Une pochette, ou une plaque de verre quand il n'y en a pas.
struct Cover: View {
    let picture: String?
    var small = false
    var radius: CGFloat = 12
    @EnvironmentObject private var covers: Covers
    @EnvironmentObject private var link: Link
    @State private var image: (name: String, face: UIImage)?

    private var face: UIImage? {
        guard let picture else { return nil }
        return covers.ready(picture, small: small) ?? (image?.name == picture ? image?.face : nil)
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        Color.white.opacity(0.07)
            .aspectRatio(1, contentMode: .fit)
            .overlay {
                if let face {
                    Image(uiImage: face).resizable().scaledToFill()
                } else {
                    GeometryReader { g in
                        Image(systemName: "music.note").font(.system(size: g.size.width * 0.34, weight: .light)).foregroundStyle(Color.faint).frame(width: g.size.width, height: g.size.height)
                    }
                }
            }
            .clipShape(shape)
            .overlay { shape.strokeBorder(.white.opacity(0.08), lineWidth: 0.5) }
            // Le PC revient : les images qui manquaient aussi.
            .task(id: "\(picture ?? "")\(link.state == .connected)") {
                guard let picture, face == nil, let i = await covers.image(picture, small: small) else { return }
                withAnimation(.easeOut(duration: 0.2)) { image = (picture, i) }
            }
            .accessibilityHidden(true)
    }
}

/// Quatre pochettes en une, pour une playlist.
struct Mosaic: View {
    let pictures: [String?]
    var radius: CGFloat = 12

    var body: some View {
        let some = pictures.compactMap { $0 }.reduce(into: [String]()) { if $0.count < 4 && !$0.contains($1) { $0.append($1) } }
        if some.count < 4 { Cover(picture: some.first, radius: radius) } else {
            let side = { (a: Int) in HStack(spacing: 0) { Cover(picture: some[a], radius: 0); Cover(picture: some[a + 1], radius: 0) } }
            VStack(spacing: 0) { side(0); side(2) }.clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
        }
    }
}
