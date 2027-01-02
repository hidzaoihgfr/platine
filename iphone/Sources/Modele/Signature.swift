import Foundation

/// Jusqu'à quand Apple laisse cette appli s'ouvrir : sept jours avec un identifiant gratuit, sauf si l'outil du PC la signe à nouveau.
/// C'est écrit dans un fichier joint à l'appli : une enveloppe scellée par Apple, autour d'une liste lisible.
func expiry(of profile: Data) -> Date? {
    guard let from = profile.range(of: Data("<?xml".utf8))?.lowerBound,
          let to = profile.range(of: Data("</plist>".utf8), in: from..<profile.endIndex)?.upperBound,
          let list = try? PropertyListSerialization.propertyList(from: Data(profile[from..<to]), format: nil) as? [String: Any] else { return nil }
    return list["ExpirationDate"] as? Date
}

/// « mardi vers 14 h » : assez précis pour s'y prendre à temps.
func deadline(_ d: Date, zone: TimeZone = .current) -> String {
    let f = DateFormatter()
    f.locale = Locale(identifier: "fr_FR")
    f.timeZone = zone
    f.dateFormat = "EEEE 'vers' H 'h'"
    return f.string(from: d)
}
