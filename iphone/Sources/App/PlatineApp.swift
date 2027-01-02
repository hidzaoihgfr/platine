import SwiftUI

@main
struct PlatineApp: App {
    @UIApplicationDelegateAdaptor(Delegate.self) private var delegate

    var body: some Scene {
        WindowGroup { Door() }
    }
}

/// Rien ne naît avant que les fichiers de l'appli soient lisibles : sans eux, elle oublierait le PC et ce qui est téléchargé.
private struct Door: View {
    @State private var all: Everything? = Disk.isClosed ? nil : .shared
    @Environment(\.scenePhase) private var phase

    var body: some View {
        ZStack {
            Color("Fond").ignoresSafeArea()
            if let all {
                Root()
                    .environmentObject(all.nav)
                    .environmentObject(all.link)
                    .environmentObject(all.store)
                    .environmentObject(all.covers)
                    .environmentObject(all.downloads)
                    .environmentObject(all.player)
                    .environmentObject(all.notices)
                    .task {
                        await all.open()
                        all.active(phase == .active)
                    }
            }
        }
        .preferredColorScheme(.dark)
        .tint(.white)
        .task {
            while all == nil {
                try? await Task.sleep(nanoseconds: 200_000_000)
                if !Disk.isClosed { all = .shared }
            }
        }
        .onOpenURL { url in
            if let i = Invitation(url) { all?.nav.invitation = i }
        }
        .onChange(of: phase) { p in all?.active(p == .active) }
    }
}

final class Delegate: NSObject, UIApplicationDelegate {
    /// iOS réveille l'appli : des téléchargements se sont finis sans elle.
    func application(_ app: UIApplication, handleEventsForBackgroundURLSession id: String, completionHandler: @escaping () -> Void) {
        guard id == Downloads.name, !Disk.isClosed else { return completionHandler() }
        Everything.shared.downloads.wake = completionHandler
        Task { await Everything.shared.open() }
    }
}
