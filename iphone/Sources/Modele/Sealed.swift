import Foundation

/// Vrai si l'un de ces fichiers existe sans pouvoir être lu. Entre le redémarrage de l'iPhone et son premier déverrouillage,
/// rien de ce que garde une appli n'est lisible, et iOS en ouvre pourtant parfois une d'avance. Elle se croirait alors toute neuve.
func isSealed(_ files: [URL]) -> Bool {
    files.contains { f in
        guard FileManager.default.fileExists(atPath: f.path) else { return false }
        guard let h = try? FileHandle(forReadingFrom: f) else { return true }
        try? h.close()
        return false
    }
}
