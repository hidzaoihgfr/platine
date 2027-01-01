#if canImport(AVFoundation)
import AVFoundation
import XCTest

/// Ce que l'iPhone sait lire, mesuré plutôt que supposé. Le Vorbis, lui, passe par `VorbisWave`.
final class FormatsTests: XCTestCase {
    func testWhatPlays() async throws {
        let dir = try XCTUnwrap(Bundle(for: Self.self).url(forResource: "sons", withExtension: nil))
        for (name, plays) in [("son.mp3", true), ("son.m4a", true), ("son.aac", true), ("son.flac", true), ("son.wav", true), ("son.opus", true), ("son.ogg", false)] {
            let asset = AVURLAsset(url: dir.appendingPathComponent(name))
            let playable = (try? await asset.load(.isPlayable)) ?? false
            XCTAssertEqual(playable, plays, name)
        }
    }
}
#endif
