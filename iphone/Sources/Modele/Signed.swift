import Foundation

/// De quoi lire la copie en ligne de la musique : où elle est, et une clé qui ne sait que lire. Le PC le donne, chiffré.
struct Pass: Codable, Equatable {
    /// Change quand le PC se relie à l'hébergeur : cette clé-ci ne vaut alors plus rien.
    let tag: String
    let url: String
    let region: String
    let bucket: String
    let id: String
    let secret: String
}

/// Les deux calculs dont une signature a besoin. Dans l'appli, ce sont ceux d'Apple.
struct Sums {
    let mac: (_ key: Data, _ text: String) -> Data
    let digest: (_ text: String) -> Data
}

func hex(_ d: Data) -> String { d.map { ($0 < 16 ? "0" : "") + String($0, radix: 16) }.joined() }
func unhex(_ s: String) -> Data? {
    let c = Array(s.utf8)
    guard c.count % 2 == 0 else { return nil }
    var out = Data()
    for i in stride(from: 0, to: c.count, by: 2) {
        guard let b = UInt8(String(decoding: c[i..<i + 2], as: UTF8.self), radix: 16) else { return nil }
        out.append(b)
    }
    return out
}

private let simple = CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.~")
private func escape(_ s: String, _ allowed: CharacterSet = simple) -> String { s.addingPercentEncoding(withAllowedCharacters: allowed) ?? "" }

/// « 20130524T000000Z »
private let clockwork: DateFormatter = {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .gregorian)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.timeZone = TimeZone(secondsFromGMT: 0)
    f.dateFormat = "yyyyMMdd'T'HHmmss'Z'"
    return f
}()

private let letterDate: DateFormatter = {
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.timeZone = TimeZone(secondsFromGMT: 0)
    f.dateFormat = "EEE, dd MMM yyyy HH:mm:ss 'GMT'"
    return f
}()
/// L'heure qu'un serveur donne avec chaque réponse : « Fri, 01 Jan 2027 20:14:41 GMT ».
func readDate(_ s: String) -> Date? { letterDate.date(from: s) }

/// Une adresse signée : elle suffit, seule, pour faire cette demande-là, pendant `lasts` secondes. Comme `coeur/src/web/s3.rs`.
func signedAddress(_ method: String, _ base: String, _ path: String, query: [(String, String)] = [], region: String, id: String, secret: String, at: Date, lasts: Int, _ sums: Sums) -> String {
    let time = clockwork.string(from: at), day = String(time.prefix(8))
    let scope = "\(day)/\(region)/s3/aws4_request"
    let common = [("X-Amz-Algorithm", "AWS4-HMAC-SHA256"), ("X-Amz-Credential", "\(id)/\(scope)"), ("X-Amz-Date", time), ("X-Amz-Expires", String(lasts)), ("X-Amz-SignedHeaders", "host")]
    let all = (query + common).map { (escape($0.0), escape($0.1)) }.sorted { ($0.0, $0.1) < ($1.0, $1.1) }
    let line = all.map { "\($0.0)=\($0.1)" }.joined(separator: "&")
    let place = escape(path, simple.union(CharacterSet(charactersIn: "/")))
    let host = base.components(separatedBy: "://").last ?? base
    let asked = [method, place, line, "host:\(host)", "", "host", "UNSIGNED-PAYLOAD"].joined(separator: "\n")
    let text = ["AWS4-HMAC-SHA256", time, scope, hex(sums.digest(asked))].joined(separator: "\n")
    let key = [day, region, "s3", "aws4_request"].reduce(Data("AWS4\(secret)".utf8)) { sums.mac($0, $1) }
    return "\(base)\(place)?\(line)&X-Amz-Signature=\(hex(sums.mac(key, text)))"
}

extension Pass {
    /// Où lire ce fichier-là : un morceau, une pochette, la bibliothèque.
    func address(_ name: String, at: Date, lasts: Int, _ sums: Sums) -> URL? {
        URL(string: signedAddress("GET", url, "/\(bucket)/\(name)", region: region, id: id, secret: secret, at: at, lasts: lasts, sums))
    }
}

/// Une maison se reconnaît au début de ses adresses : « 192.168.1. ». Ailleurs, inutile de frapper à toutes les portes.
func sameHome(_ a: String, _ b: String) -> Bool {
    let x = a.split(separator: "."), y = b.split(separator: ".")
    return x.count == 4 && y.count == 4 && x.prefix(3) == y.prefix(3)
}
