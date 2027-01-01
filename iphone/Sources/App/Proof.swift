import CryptoKit
import Foundation
import Security

/// Comment l'iPhone prouve qui il est, sans jamais envoyer de secret. Les mêmes calculs que `coeur/src/proof.rs`.
enum Proof {
    private static func mac(_ key: Data, _ parts: [String]) -> Data {
        Data(HMAC<SHA256>.authenticationCode(for: Data(parts.joined(separator: "\n").utf8), using: SymmetricKey(data: key)))
    }
    static func sign(_ key: Data, _ parts: String...) -> String { hex(mac(key, parts)) }
    /// La clé de cet iPhone, tirée du code que montre le PC.
    static func key(_ code: String, _ device: String) -> Data { mac(Data(code.utf8), ["appareil", device]) }
    static func digest(_ body: Data) -> String { hex(Data(SHA256.hash(data: body))) }
    static func hex(_ d: Data) -> String { d.map { String(format: "%02x", $0) }.joined() }
}

/// Le trousseau de l'iPhone : la clé qui le relie au PC n'est écrite nulle part ailleurs.
enum Secrets {
    private static let place: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: "app.musique.iphone", kSecAttrAccount: "pc"]

    static func read() -> Data? {
        var out: CFTypeRef?
        let ask = place.merging([kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne]) { $1 }
        return SecItemCopyMatching(ask as CFDictionary, &out) == errSecSuccess ? out as? Data : nil
    }

    @discardableResult
    static func write(_ key: Data?) -> Bool {
        SecItemDelete(place as CFDictionary)
        guard let key else { return true }
        // Lisible téléphone verrouillé : la musique continue dans la poche.
        let add = place.merging([kSecValueData: key, kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]) { $1 }
        return SecItemAdd(add as CFDictionary, nil) == errSecSuccess
    }
}

/// Les petits fichiers de l'appli. Ils se retrouvent tous sur le PC : inutile de les envoyer dans la sauvegarde.
enum Disk {
    static let home: URL = {
        var u = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Platine", isDirectory: true)
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true)
        var v = URLResourceValues()
        v.isExcludedFromBackup = true
        try? u.setResourceValues(v)
        return u
    }()
    static func folder(_ name: String) -> URL {
        let u = home.appendingPathComponent(name, isDirectory: true)
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true)
        return u
    }
    static func read<T: Decodable>(_ type: T.Type, _ name: String) -> T? {
        (try? Data(contentsOf: home.appendingPathComponent(name))).flatMap { try? JSONDecoder().decode(type, from: $0) }
    }
    static func write<T: Encodable>(_ value: T, _ name: String) {
        if let d = try? JSONEncoder().encode(value) { try? d.write(to: home.appendingPathComponent(name), options: .atomic) }
    }
    /// Comme à l'installation.
    static func erase() {
        for f in (try? FileManager.default.contentsOfDirectory(at: home, includingPropertiesForKeys: nil)) ?? [] { try? FileManager.default.removeItem(at: f) }
    }
}
