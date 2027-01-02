import Foundation

private let french = Locale(identifier: "fr_FR")

/// « 3:58 », « 1:02:07 ».
func clock(_ seconds: Double) -> String {
    guard seconds.isFinite, seconds >= 0 else { return "–:––" }
    let s = Int(seconds)
    let two = { (n: Int) in n < 10 ? "0\(n)" : "\(n)" }
    return s < 3600 ? "\(s / 60):\(two(s % 60))" : "\(s / 3600):\(two(s / 60 % 60)):\(two(s % 60))"
}

/// La durée d'un morceau, ou un tiret tant qu'on ne la connaît pas.
func length(_ seconds: Double) -> String { seconds > 0 ? clock(seconds) : "–:––" }

/// « 31 min », « 2 h 05 ».
func total(_ seconds: Double) -> String {
    let min = Int((seconds / 60).rounded())
    if min < 1 { return "moins d’une minute" }
    return min < 60 ? "\(min) min" : "\(number(min / 60)) h \(min % 60 < 10 ? "0" : "")\(min % 60)"
}

/// « 0.10.0 » vient après « 0.9.3 ». Un numéro que l'on ne comprend pas n'est jamais plus récent.
func newer(_ a: String, _ b: String) -> Bool {
    func parts(_ v: String) -> [Int]? {
        let p = v.split(separator: ".", omittingEmptySubsequences: false).map { Int($0) }
        return p.count == 3 && !p.contains(nil) ? p.compactMap { $0 } : nil
    }
    guard let x = parts(a), let y = parts(b) else { return false }
    return y.lexicographicallyPrecedes(x)
}

func number(_ n: Int) -> String { n.formatted(.number.locale(french)) }

/// « 1 titre », « 1 204 titres ».
func count(_ n: Int, _ one: String, _ many: String? = nil) -> String { "\(number(n)) \(n < 2 ? one : many ?? one + "s")" }

/// « 74 Mo », « 1,2 Go ».
func weight(_ bytes: Int) -> String {
    let mega = Double(bytes) / 1_000_000
    if mega < 1 { return bytes == 0 ? "0 Mo" : "moins d’1 Mo" }
    if mega < 1000 { return "\(Int(mega.rounded())) Mo" }
    return (mega / 1000).formatted(.number.precision(.fractionLength(0...1)).locale(french)) + " Go"
}

/// « à l’instant », « il y a 12 min », « hier », « le 3 janvier ».
func ago(_ then: Date, now: Date = Date(), calendar: Calendar = .current) -> String {
    let min = Int(now.timeIntervalSince(then) / 60)
    if min < 2 { return "à l’instant" }
    if min < 60 { return "il y a \(min) min" }
    let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: then), to: calendar.startOfDay(for: now)).day ?? 0
    if days < 1 { return "il y a \(min / 60) h" }
    return days == 1 ? "hier" : "le " + then.formatted(.dateTime.day().month(.wide).locale(french))
}
