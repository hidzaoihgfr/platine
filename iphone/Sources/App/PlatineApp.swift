import SwiftUI

@main
struct PlatineApp: App {
    @UIApplicationDelegateAdaptor(Delegate.self) private var delegate
    @Environment(\.scenePhase) private var phase
    private let all = Everything.shared

    var body: some Scene {
        WindowGroup {
            Root()
                .environmentObject(all.nav)
                .environmentObject(all.link)
                .environmentObject(all.store)
                .environmentObject(all.covers)
                .environmentObject(all.downloads)
                .environmentObject(all.player)
                .environmentObject(all.notices)
                .preferredColorScheme(.dark)
                .tint(.white)
                .task {
                    await all.open()
                    all.active(phase == .active)
                }
                .onOpenURL { url in
                    if let i = Invitation(url) { all.nav.invitation = i }
                }
        }
        .onChange(of: phase) { p in all.active(p == .active) }
    }
}

final class Delegate: NSObject, UIApplicationDelegate {
    /// iOS réveille l'appli : des téléchargements se sont finis sans elle.
    func application(_ app: UIApplication, handleEventsForBackgroundURLSession id: String, completionHandler: @escaping () -> Void) {
        guard id == Downloads.name else { return completionHandler() }
        Everything.shared.downloads.wake = completionHandler
        Task { await Everything.shared.open() }
    }
}
