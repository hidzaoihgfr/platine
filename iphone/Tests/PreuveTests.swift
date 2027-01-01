#if canImport(CryptoKit)
import XCTest
@testable import Platine

/// Valeurs calculées par un troisième programme. Le PC vérifie les mêmes : `coeur/src/proof.rs`.
final class PreuveTests: XCTestCase {
    func testSameAsThePc() {
        let code = "K7QXM2PD9RTV4WYZ", id = "11111111-2222-3333-4444-555555555555"
        let key = Proof.key(code, id)
        XCTAssertEqual(Proof.hex(key), "9eb2d659f4baa732854a39bebae7e5a05a21446a420350f3299bf281de1b198f")
        XCTAssertEqual(Proof.sign(Data(code.utf8), "relier", id, "iPhone d'essai", "1798800000"), "1afe87890f575d6a5484f0399b65c655472df210016c486929c90441f79f9748")
        XCTAssertEqual(Proof.sign(Data(code.utf8), "pc", id), "5f6d696d5c255f2ed4dae63d5099964bc4fdb273b60e22b6b265000de60b2a0e")
        XCTAssertEqual(Proof.sign(key, "GET", "/audio/12.mp3", "1798800000", Proof.digest(Data())), "34b671ac814865ccaa7a4654e4d1a1b6615d1caf6525813817f13e50a5413067")
    }
}
#endif
