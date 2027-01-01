import AVFoundation
import XCTest

/// Ce que l'iPhone sait lire, mesuré plutôt que supposé.
final class FormatsTests: XCTestCase {
    func testWhatPlays() async throws {
        let dir = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "sons", withExtension: nil))
        for file in try FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil).sorted(by: { $0.path < $1.path }) {
            let asset = AVURLAsset(url: file)
            let playable = (try? await asset.load(.isPlayable)) ?? false
            let duration = (try? await asset.load(.duration).seconds) ?? -1
            let player = await AVPlayer(playerItem: AVPlayerItem(asset: asset))
            await player.play()
            try await Task.sleep(nanoseconds: 1_200_000_000)
            let at = await player.currentTime().seconds
            print("FORMAT|\(file.lastPathComponent)|jouable \(playable)|durée \(duration)|position \(at)|\(ProcessInfo.processInfo.operatingSystemVersionString)")
        }
    }
}
