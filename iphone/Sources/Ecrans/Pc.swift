import SwiftUI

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
                        Circle().fill(link.state == .connected ? .white : link.state == .searching ? Color.faint : Color.alert).frame(width: 8, height: 8).shadow(color: .white.opacity(link.state == .connected ? 0.8 : 0), radius: 5)
                        Text(state).font(.callout).foregroundStyle(Color.soft)
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityIdentifier("état")
                }
                if link.state == .away { Text(Trouble.away.localizedDescription).font(.subheadline).foregroundStyle(Color.soft).multilineTextAlignment(.center) }
                if link.state == .stranger {
                    Wide(title: "Scanner un nouveau code", icon: "qrcode.viewfinder", pearl: true) { scanning = true }
                } else {
                    Wide(title: busy ? "Un instant…" : link.state == .connected ? "Actualiser ma musique" : "Chercher mon PC", icon: "arrow.clockwise") {
                        guard !busy else { return }
                        busy = true
                        Task {
                            if link.state == .connected { await store.refresh() } else { await link.find() }
                            busy = false
                        }
                    }
                }
            }
            .padding(20)
            .glass(28)
            .padding(.top, 18)

            VStack(spacing: 0) {
                fact("Musique", store.known ? "\(count(store.index.byId.count, "titre")), \(count(store.index.albums.count, "album"))" : "–")
                Divider().overlay(.white.opacity(0.06))
                fact("Dernière mise à jour", store.synced.map { ago($0) } ?? "jamais")
                Divider().overlay(.white.opacity(0.06))
                fact("Platine", Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "")
            }
            .padding(.horizontal, 16).padding(.vertical, 4)
            .glass(24)
            .padding(.top, 14)

            Wide(title: "Se relier à un autre PC", icon: "qrcode.viewfinder") { scanning = true }.padding(.top, 14)
            Button("Oublier ce PC") { nav.ask = .forget }.font(.callout.weight(.medium)).foregroundStyle(Color.soft).frame(maxWidth: .infinity, minHeight: 50).padding(.top, 6)
        }
        .sheet(isPresented: $scanning) { Connect().foregroundStyle(.white) }
    }

    private var state: String {
        switch link.state {
        case .connected: return "Connecté"
        case .searching: return "Je le cherche…"
        case .away: return "Il ne répond pas"
        case .stranger: return "Il ne connaît plus cet iPhone"
        }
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
