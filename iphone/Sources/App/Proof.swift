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

    /// De quoi signer les adresses de la copie en ligne.
    static let sums = Sums(
        mac: { key, text in Data(HMAC<SHA256>.authenticationCode(for: Data(text.utf8), using: SymmetricKey(data: key))) },
        digest: { Data(SHA256.hash(data: Data($0.utf8))) }
    )

    /// Ouvre ce que le PC a chiffré pour cet iPhone seul.
    static func unhide(_ sealed: String, _ key: Data) -> Data? {
        guard let d = unhex(sealed), let box = try? ChaChaPoly.SealedBox(combined: d) else { return nil }
        return try? ChaChaPoly.open(box, using: SymmetricKey(data: mac(key, ["web"])))
    }
}

/// Le trousseau de l'iPhone : ses clés ne sont écrites nulle part ailleurs.
enum Secrets {
    /// Celle qui le relie au PC, et celle qui lit la copie en ligne.
    enum Name: String { case pc, web }

    private static func place(_ n: Name) -> [CFString: Any] { [kSecClass: kSecClassGenericPassword, kSecAttrService: "app.musique.iphone", kSecAttrAccount: n.rawValue] }

    static func read(_ n: Name) -> Data? {
        var out: CFTypeRef?
        let ask = place(n).merging([kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne]) { $1 }
        return SecItemCopyMatching(ask as CFDictionary, &out) == errSecSuccess ? out as? Data : nil
    }

    @discardableResult
    static func write(_ key: Data?, _ n: Name) -> Bool {
        SecItemDelete(place(n) as CFDictionary)
        guard let key else { return true }
        // Lisible téléphone verrouillé : la musique continue dans la poche.
        let add = place(n).merging([kSecValueData: key, kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]) { $1 }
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
    /// Vrai tant que l'iPhone n'a pas été déverrouillé depuis son redémarrage : rien n'est lisible, et rien ne doit s'écrire.
    static var isClosed: Bool {
        #if DEBUG
        // Les essais ne peuvent pas redémarrer l'iPhone : ils font comme si, pendant quelques secondes.
        if CommandLine.arguments.contains("--scelle"), Date().timeIntervalSince(started) < 4 { return true }
        #endif
        return isSealed(["pc.json", "telecharges.json", "bibliotheque.json", "changements.json", "file.json"].map { home.appendingPathComponent($0) })
    }
    #if DEBUG
    private static let started = Date()
    #endif

    /// Comme à l'installation.
    static func erase() {
        for f in (try? FileManager.default.contentsOfDirectory(at: home, includingPropertiesForKeys: nil)) ?? [] { try? FileManager.default.removeItem(at: f) }
    }
}
