import SwiftUI

/// La signature d'Apple sous cette appli. Elle ne change que si l'appli est réinstallée : la lire une fois suffit.
enum Signature {
    static let until: Date? = {
        #if DEBUG
        if CommandLine.arguments.contains("--expire") { return Date().addingTimeInterval(30 * 3600) }
        #endif
        return Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision").flatMap { try? Data(contentsOf: $0) }.flatMap(expiry)
    }()
    /// Moins de deux jours : si l'outil du PC ne s'en est pas encore occupé, il faut l'y aider.
    static var isShort: Bool { until.map { $0.timeIntervalSinceNow < 48 * 3600 } ?? false }
    /// AltStore laisse cette marque dans les applis qu'il installe. Lui sait les renouveler, et les mettre à jour, depuis l'iPhone même.
    static let byAltStore: Bool = {
        #if DEBUG
        if CommandLine.arguments.contains("--altstore") { return true }
        #endif
        return Bundle.main.object(forInfoDictionaryKey: "ALTBundleIdentifier") != nil
    }()
}

/// L'onglet « Connexion » : où en est le lien avec le PC.
struct PcScreen: View {
    @EnvironmentObject private var link: Link
    @EnvironmentObject private var store: Store
    @EnvironmentObject private var nav: Nav
    @State private var busy = false
    @State private var scanning = false

    var body: some View {
        Page {
            Title("Connexion")
            VStack(spacing: 16) {
                Desk().frame(height: 150).padding(.top, 8)
                VStack(spacing: 5) {
                    Text(link.pc?.name ?? "").font(.title2.weight(.semibold)).tracking(-0.4)
                    HStack(spacing: 7) {
                        Circle().fill(good ? .white : link.state == .searching ? Color.faint : Color.alert).frame(width: 8, height: 8).shadow(color: .white.opacity(good ? 0.8 : 0), radius: 5)
                        Text(state).font(.callout).foregroundStyle(Color.soft)
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityIdentifier("état")
                }
                if link.state == .away {
                    Text(link.source == .web ? "Ton PC n’est pas là. Écoute et télécharge quand même : ta musique vient d’internet." : Trouble.away.localizedDescription).font(.subheadline).foregroundStyle(Color.soft).multilineTextAlignment(.center)
                }
                if link.state == .stranger {
                    Wide(title: "Scanner un nouveau code", icon: "qrcode.viewfinder", pearl: true) { scanning = true }
                } else {
                    Wide(title: busy ? "Un instant…" : link.state == .connected ? "Actualiser ma musique" : "Chercher mon PC", icon: "arrow.clockwise") {
                        guard !busy else { return }
                        busy = true
                        Task {
                            if link.state == .connected { await store.refresh() } else { await link.find(wide: true) }
                            busy = false
                        }
                    }
                }
            }
            .padding(20)
            .glass(28)
            .padding(.top, 18)

            if let next = store.next {
                // Apple ne laisse pas une appli installée ainsi se remplacer toute seule.
                let how = Signature.byAltStore ? "Ouvre AltStore, onglet « My Apps », et touche « Update »." : "Sur ton PC, ouvre Platine puis Réglages, et clique sur « Mettre à jour » à côté du nom de cet iPhone."
                word("arrow.down.circle", "Platine \(next) est prêt", how)
                    .accessibilityIdentifier("nouvelle version")
            }
            if let until = Signature.until, Signature.isShort {
                let how = Signature.byAltStore ? "Ouvre AltStore et touche « Refresh All »." : "Ouvre Sideloadly sur ton PC, avec l’iPhone à côté : il s’en charge."
                word("clock.badge.exclamationmark", "À renouveler avant \(deadline(until))", "Apple demande de signer à nouveau les applis gratuites tous les sept jours. \(how) Ta musique reste.")
                    .accessibilityIdentifier("signature")
            }

            VStack(spacing: 0) {
                fact("Musique", store.known ? "\(count(store.index.byId.count, "titre")), \(count(store.index.albums.count, "album"))" : "–")
                Divider().overlay(.white.opacity(0.06))
                fact("Dernière mise à jour", store.synced.map { ago($0) } ?? "jamais")
                Divider().overlay(.white.opacity(0.06))
                fact("Hors de chez toi", link.pass == nil ? "pas encore en ligne" : "\(count(store.index.byId.values.filter { $0.web != nil }.count, "titre")) en ligne")
                Divider().overlay(.white.opacity(0.06))
                fact("Platine", Link.version)
                if let until = Signature.until {
                    Divider().overlay(.white.opacity(0.06))
                    fact("Signée par Apple", "jusqu’à \(deadline(until))")
                }
            }
            .padding(.horizontal, 16).padding(.vertical, 4)
            .glass(24)
            .padding(.top, 14)
            if link.pass == nil, link.state == .connected {
                Text("Pour écouter hors de chez toi, mets ta musique en ligne depuis les réglages de Platine, sur ton PC.").font(.footnote).foregroundStyle(Color.faint).padding(.horizontal, 6).padding(.top, 10)
            }

            Wide(title: "Se relier à un autre PC", icon: "qrcode.viewfinder") { scanning = true }.padding(.top, 14)
            Button("Oublier ce PC") { nav.ask = .forget }.font(.callout.weight(.medium)).foregroundStyle(Color.soft).frame(maxWidth: .infinity, minHeight: 50).padding(.top, 6)
        }
        .sheet(isPresented: $scanning) { Connect().foregroundStyle(.white) }
    }

    private var good: Bool { link.state == .connected || (link.state == .away && link.source == .web) }

    private var state: String {
        switch link.state {
        case .connected: return "Connecté"
        case .searching: return "Je le cherche…"
        case .away: return link.source == .web ? "Depuis le web" : "Il ne répond pas"
        case .stranger: return "Il ne connaît plus cet iPhone"
        }
    }

    /// Quelque chose à faire, et comment.
    private func word(_ icon: String, _ title: String, _ text: String) -> some View {
        HStack(alignment: .top, spacing: 14) {
            Image(systemName: icon).font(.title2.weight(.medium)).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(.callout.weight(.semibold))
                Text(text).font(.subheadline).foregroundStyle(Color.soft)
            }
            Spacer(minLength: 0)
        }
        .padding(16)
        .glass(24)
        .padding(.top, 14)
        .accessibilityElement(children: .combine)
    }

    private func fact(_ name: String, _ value: String) -> some View {
        HStack {
            Text(name)
            Spacer()
            Text(value).foregroundStyle(Color.soft).multilineTextAlignment(.trailing)
        }
        .font(.callout)
        .frame(minHeight: 48)
        .accessibilityElement(children: .combine)
    }
}
