import XCTest
@testable import Platine

/// Les signatures qui ouvrent la copie en ligne. Le PC vérifie les mêmes : `coeur/src/web/s3.rs`.
func checkSignatures(_ sums: Sums) {
    // L'exemple publié par Amazon, qui a inventé cette façon de signer.
    let day = Date(timeIntervalSince1970: 1_369_353_600)
    let example = signedAddress("GET", "https://examplebucket.s3.amazonaws.com", "/test.txt", region: "us-east-1", id: "AKIAIOSFODNN7EXAMPLE", secret: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY", at: day, lasts: 86_400, sums)
    XCTAssertTrue(example.hasSuffix("&X-Amz-Signature=aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404"), example)
    // Les mêmes demandes, signées par son outil officiel.
    let cases: [(String, String, String, [(String, String)], Int, String)] = [
        ("GET", "https://s3.eu-central-003.backblazeb2.com", "/platine-0011223344556677/morceaux/12-1a2b3c4d.mp3", [], 93600, "43b48c08cac94145767b28015252da98d11df123f396c97043b2cd5a492cd03c"),
        ("PUT", "http://127.0.0.1:4950", "/platine-aa/bibliotheque", [], 3600, "81fdfedaa80a4f3e66d7eabcc6684f0ec5c0d64c4ff58ac9b38178254b6d7af4"),
        ("DELETE", "https://s3.eu-central-003.backblazeb2.com", "/platine-aa/pochettes/abc-p.jpg", [("versionId", "4_z27c88f1d182b150646ff0b16_f1004ba650fe24e6b_d20270101_m012853_c003_v0312000_t0049")], 3600, "8c1fb2e9167ebcc04e0dafc3070ca9746352c27da3a50fde06513e8159c97a33"),
        ("GET", "https://s3.eu-central-003.backblazeb2.com", "/platine-aa", [("versions", ""), ("max-keys", "1000"), ("key-marker", "morceaux/é 1+2&3.mp3"), ("version-id-marker", "a/b=c")], 60, "9a7c7ddff32c323326b3562ba00bfb5fd6e1962e345074f49accf42cc1a037dd"),
    ]
    for (method, base, path, query, lasts, expected) in cases {
        let url = signedAddress(method, base, path, query: query, region: "eu-central-003", id: "0035a1b2c3d4e5f0000000001", secret: "K003secret+/=x", at: Date(timeIntervalSince1970: 1798859045), lasts: lasts, sums)
        XCTAssertTrue(url.hasSuffix("&X-Amz-Signature=" + expected), "\(method) \(path) : \(url)")
        XCTAssertNotNil(URL(string: url))
    }
}

final class SigneTests: XCTestCase {
    #if canImport(CryptoKit)
    func testSignatures() { checkSignatures(Proof.sums) }

    /// Chiffré par une troisième bibliothèque. Le PC vérifie le même message : `coeur/src/proof.rs`.
    func testOpensWhatThePcHides() {
        let key = Proof.key("K7QXM2PD9RTV4WYZ", "11111111-2222-3333-4444-555555555555")
        let sealed = "000102030405060708090a0b65cb017b4d742376c03209cf93eb44f4b9458d8c5d4c3b0baf7f50ed"
        XCTAssertEqual(Proof.unhide(sealed, key).map { String(decoding: $0, as: UTF8.self) }, "clé d'essai")
        XCTAssertNil(Proof.unhide(sealed.replacingOccurrences(of: "65cb", with: "65cc"), key), "un message abîmé ne s'ouvre pas")
        XCTAssertNil(Proof.unhide("pas du tout", key))
    }
    #endif

    func testHex() {
        XCTAssertEqual(hex(Data([0, 15, 16, 255])), "000f10ff")
        XCTAssertEqual(unhex("000f10FF"), Data([0, 15, 16, 255]))
        XCTAssertNil(unhex("0"))
        XCTAssertNil(unhex("zz"))
    }

    func testServerDates() {
        XCTAssertEqual(readDate("Fri, 01 Jan 2027 20:14:41 GMT")?.timeIntervalSince1970, 1_798_834_481)
        XCTAssertNil(readDate("demain"))
    }

    func testHomes() {
        XCTAssertTrue(sameHome("192.168.1.12", "192.168.1.40"))
        XCTAssertFalse(sameHome("192.168.1.12", "192.168.0.40"))
        XCTAssertFalse(sameHome("192.168.1.12", ""))
    }

    /// La bibliothèque en ligne dit en plus où trouver chaque morceau. Celle d'un PC plus ancien ne le dit pas.
    func testOnlineLibrary() throws {
        let track = #"{"id":1,"title":"Ocre","artist":"","album":null,"albumArtist":null,"albumKey":"","track":null,"disc":null,"year":null,"duration":2,"picture":null,"added":5,"favorite":null,"plays":0,"played":null,"kind":"mp3","size":9"#
        let new = try JSONDecoder().decode(Library.self, from: Data(#"{"at":1798800000000,"web":"a1b2","playlists":[],"tracks":[\#(track),"web":"morceaux/1-aa.mp3"}]}"#.utf8))
        XCTAssertEqual([new.web, new.tracks[0].web], ["a1b2", "morceaux/1-aa.mp3"])
        XCTAssertEqual(new.at, 1_798_800_000_000)
        let old = try JSONDecoder().decode(Library.self, from: Data(#"{"playlists":[],"tracks":[\#(track)}]}"#.utf8))
        XCTAssertEqual([old.web, old.tracks[0].web], [nil, nil])
    }
}
