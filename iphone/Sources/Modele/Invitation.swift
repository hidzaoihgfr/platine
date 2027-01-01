import Foundation

/// Ce que dit le QR code du PC : « platine://relier?h=192.168.1.20&p=4533&c=…&i=…&n=SALON ».
struct Invitation: Equatable {
    var hosts: [String]
    var port: Int
    var code: String
    /// Ce qui distingue ce PC d'un autre.
    var pc: String
    var name: String

    init?(_ url: URL) {
        guard url.scheme == "platine", url.host == "relier", let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems else { return nil }
        let all = Dictionary(items.map { ($0.name, $0.value ?? "") }, uniquingKeysWith: { a, _ in a })
        guard let code = Invitation.code(all["c"] ?? ""), let port = Int(all["p"] ?? ""), (1...65535).contains(port), let pc = all["i"], !pc.isEmpty else { return nil }
        hosts = (all["h"] ?? "").split(separator: ",").map(String.init).filter { address($0) != nil }
        self.port = port
        self.code = code
        self.pc = pc
        name = all["n"].flatMap { $0.isEmpty ? nil : $0 } ?? "Mon PC"
    }

    /// Un code recopié à la main : ni les tirets, ni les minuscules, ni les lettres qui se confondent ne comptent.
    static func code(_ typed: String) -> String? {
        let alphabet = Set("0123456789ABCDEFGHJKMNPQRSTVWXYZ")
        let c = typed.uppercased().filter { !$0.isWhitespace && $0 != "-" }.map { $0 == "O" ? "0" : $0 == "I" || $0 == "L" ? "1" : $0 }
        return c.count == 16 && c.allSatisfy(alphabet.contains) ? String(c) : nil
    }
}

/// « 192.168.1.20 » en nombre, ou rien si ce n'est pas une adresse.
func address(_ s: String) -> UInt32? {
    let parts = s.split(separator: ".", omittingEmptySubsequences: false)
    guard parts.count == 4 else { return nil }
    var n: UInt32 = 0
    for p in parts {
        guard let b = UInt8(p) else { return nil }
        n = n << 8 | UInt32(b)
    }
    return n
}

/// Les 253 autres adresses du même petit réseau, les plus proches d'abord : le PC peut avoir changé d'adresse depuis.
func neighbours(_ mine: String) -> [String] {
    guard let n = address(mine) else { return [] }
    let last = Int(n & 255)
    return (1...254).filter { $0 != last }.sorted { abs($0 - last) < abs($1 - last) }.map { i in
        let a = n & 0xFFFF_FF00 | UInt32(i)
        return [24, 16, 8, 0].map { String(a >> UInt32($0) & 255) }.joined(separator: ".")
    }
}
