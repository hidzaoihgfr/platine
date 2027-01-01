import XCTest
@testable import Platine

final class VorbisTests: XCTestCase {
    private func sound(_ name: String) -> URL {
        #if canImport(UIKit)
        return Bundle(for: Self.self).url(forResource: "sons", withExtension: nil)!.appendingPathComponent(name)
        #else
        return URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../coeur/tests/sons/\(name)")
        #endif
    }

    func testSeenAsAWaveFile() throws {
        let w = try XCTUnwrap(VorbisWave(sound("son.ogg")))
        let all = w.read(from: 0, count: .max / 2)
        XCTAssertEqual(all.count, w.size)
        XCTAssertEqual(String(decoding: all.prefix(4) + all[8..<12] + all[36..<40], as: UTF8.self), "RIFFWAVEdata")
        let n = { (i: Int) in Int(all[i]) | Int(all[i + 1]) << 8 | Int(all[i + 2]) << 16 | Int(all[i + 3]) << 24 }
        XCTAssertEqual([n(4), n(40)], [w.size - 8, w.size - 44])
        let seconds = Double(w.size - 44) / Double(n(28))
        XCTAssertEqual(seconds, 2, accuracy: 0.1)
        // Un vrai son, pas du silence.
        var loud = 0
        for i in stride(from: 44, to: all.count - 1, by: 2) {
            let sample = Int16(truncatingIfNeeded: Int(all[i]) | Int(all[i + 1]) << 8)
            loud = max(loud, abs(Int(sample)))
        }
        XCTAssertGreaterThan(loud, 500)
    }

    func testAnyPieceInAnyOrder() throws {
        let all = try XCTUnwrap(VorbisWave(sound("son.ogg"))).read(from: 0, count: .max / 2)
        let w = try XCTUnwrap(VorbisWave(sound("son.ogg")))
        // Comme le lecteur : deux octets, puis ici et là, jusqu'au bout, et en revenant en arrière.
        for (from, count) in [(0, 2), (40, 10), (44, 1), (45, 3), (all.count - 5, 5), (all.count - 5, 500), (10_001, 20_003), (30_004, 999), (7, 100), (all.count / 2, all.count)] {
            XCTAssertEqual(w.read(from: from, count: count), all[from..<min(all.count, from + count)], "\(from), \(count)")
        }
        XCTAssertEqual(w.read(from: all.count, count: 10), Data())
        XCTAssertEqual(w.read(from: -1, count: 10), Data())
    }

    func testRefusesTheRest() {
        for name in ["son.opus", "son.mp3", "absent.ogg"] { XCTAssertNil(VorbisWave(sound(name)), name) }
    }
}
