import XCTest

/// Quelqu'un prend l'iPhone en main : le vrai serveur du PC tourne à côté, avec de vrais morceaux.
final class ParcoursTests: XCTestCase {
    private let app = XCUIApplication()
    private let bench = ProcessInfo.processInfo.environment["BANC"] ?? "http://127.0.0.1:4990"

    override func setUp() { continueAfterFailure = false }

    // MARK: De quoi faire

    /// Ce que l'écran du PC demanderait.
    @discardableResult
    private func pc(_ name: String, _ args: [String: Any] = [:]) throws -> Any? {
        var r = URLRequest(url: URL(string: "\(bench)/commande/\(name)")!)
        r.httpMethod = "POST"
        r.httpBody = try JSONSerialization.data(withJSONObject: args)
        let done = expectation(description: name)
        var out: [String: Any]?
        URLSession.shared.dataTask(with: r) { d, _, _ in
            out = d.flatMap { try? JSONSerialization.jsonObject(with: $0) } as? [String: Any]
            done.fulfill()
        }.resume()
        wait(for: [done], timeout: 15)
        let answer = try XCTUnwrap(out, "le PC ne répond pas")
        XCTAssertNil(answer["error"], "\(name) : \(answer)")
        return answer["ok"]
    }
    private func invitation() throws -> [String: Any] {
        try pc("phone_invite")
        return try XCTUnwrap((try pc("phone") as? [String: Any])?["invitation"] as? [String: Any])
    }
    private func tracks() throws -> [[String: Any]] { try XCTUnwrap((try pc("library") as? [String: Any])?["tracks"] as? [[String: Any]]) }

    private func photo(_ name: String) {
        guard let dir = ProcessInfo.processInfo.environment["PHOTOS"] else { return }
        try? XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: dir).appendingPathComponent(name + ".png"))
    }
    /// Patient : ces Mac débordés mettent parfois vingt secondes à ouvrir un clavier. Un essai qui réussit n'attend pas pour autant.
    private func until(_ what: String, _ seconds: TimeInterval = 45, _ test: () -> Bool) {
        let end = Date().addingTimeInterval(seconds)
        while !test() {
            if Date() > end {
                photo("échec")
                print("ÉCRAN|\(app.debugDescription.prefix(6000))")
                return XCTFail(what)
            }
            usleep(80_000)
        }
    }
    private func see(_ e: XCUIElement, _ seconds: TimeInterval = 45) { until("absent : \(e)", seconds) { e.exists } }
    private func button(_ label: String) -> XCUIElement { app.buttons[label].firstMatch }
    /// iOS range parfois un même élément sous un autre type : seul son nom compte.
    private func any(_ id: String) -> XCUIElement { app.descendants(matching: .any)[id].firstMatch }
    private func tap(_ label: String) {
        let b = button(label)
        until("impossible à toucher : \(label)") {
            if b.exists && b.isHittable { return true }
            // Passé au-dessus de l'écran : on remonte la page.
            if b.exists && b.frame.maxY < 70 { self.app.swipeDown(velocity: .slow) }
            return false
        }
        b.tap()
    }
    /// Ouvre un album. Ceux du bas passent sous la barre d'onglets, que le doigt toucherait à leur place : on les amène d'abord au milieu.
    private func open(_ album: String) {
        let b = button("Album \(album)"), tabs = any("Onglets"), small = any("petit lecteur")
        _ = b.waitForExistence(timeout: 20)
        var tries = 0
        until("l'album \(album), bien en vue") {
            let bar = small.exists ? small.frame.minY : tabs.exists ? tabs.frame.minY : self.app.frame.height - 90
            if b.exists, b.isHittable, b.frame.midY < bar - 12, b.frame.midY > 120 { return true }
            // Absent, il est trop loin pour que l'appli le dessine : on remonte tout, puis on redescend.
            tries += 1
            if b.exists ? b.frame.midY < bar / 2 : tries % 6 < 3 { self.app.swipeDown(velocity: .slow) } else { self.app.swipeUp(velocity: .slow) }
            return false
        }
        b.tap()
    }
    /// Le titre affiché par le petit lecteur.
    private var playing: String { any("petit lecteur").label.replacingOccurrences(of: "Lecture en cours : ", with: "") }
    private var isPlaying: Bool { app.buttons["lire"].firstMatch.label == "Pause" }

    /// Ce que l'appli a joué depuis le dernier choix, et quand. Elle le note elle-même : sur un Mac débordé, l'œil du robot en manquerait.
    private var history: [(title: String, at: Double)] {
        (any("petit lecteur").value as? String ?? "").split(separator: ";").compactMap { line in
            let p = line.split(separator: "|")
            return p.count == 2 ? (String(p[0]), Double(p[1]) ?? 0) : nil
        }
    }

    /// Écoute un album jusqu'au bout : chaque morceau passe, dans l'ordre, puis la file revient au début et attend.
    private func listen(to titles: [String]) {
        until("l'album entier, puis le retour au début", 60) { self.history.count > titles.count && !self.isPlaying }
        let h = history
        XCTAssertEqual(h.map { $0.title }, titles + [titles[0]])
        let each = zip(h.dropFirst(), h).map { $0.at - $1.at }
        print("MESURE|\(zip(titles, each).map { "\($0) \(String(format: "%.1f", $1)) s" }.joined(separator: ", "))")
        slow += each.filter { $0 > 5 }.count
    }
    /// Les morceaux de deux secondes qui en ont pris plus de cinq.
    private var slow = 0

    /// Tous les albums, l'un après l'autre : aucun silence ne doit s'installer.
    func testEveryAlbum() throws {
        app.launchArguments = ["--neuf"]
        app.launch()
        see(app.staticTexts["Retrouve la musique de ton PC"])
        XCUIDevice.shared.system.open(URL(string: try XCTUnwrap(try invitation()["link"] as? String))!)
        see(button("Album Marée haute, Nora Velin"))
        let albums = [("Marée haute, Nora Velin", ["Premier rivage", "Sel et lumière", "Les bouées"]), ("Porte du sud, Les Arcades", ["Midi aux arcades", "Ocre", "La place vide", "Brique après brique"]), ("Deux lunes, Milo Sand", ["Éclipse", "Orbite basse", "Apogée"]), ("Jardin d'hiver, Ana Corail", ["Serre chaude", "Bouture", "Lierre", "Rosée"]), ("Été double, Solane", ["Mars en été", "Juillet encore", "Piscine vide", "Septembre non"])]
        for (album, titles) in albums {
            // Ces Mac sont débordés : seul un retard qui se répète, les morceaux repris du PC, vient de l'appli.
            for attempt in 1...2 {
                if attempt == 2 {
                    print("MESURE|trop lent, on recommence : \(album)")
                    app.launchArguments = ["--relire"]
                    app.launch()
                    see(button("Album \(album)"))
                }
                slow = 0
                open(album)
                tap("Tout lire")
                until("la lecture") { self.playing == titles[0] && self.isPlaying }
                listen(to: titles)
                app.navigationBars.buttons.firstMatch.tap()
                if slow == 0 { break }
            }
            XCTAssertEqual(slow, 0, "des morceaux se font attendre : \(album)")
        }
    }

    // MARK: Le parcours

    func testEverything() throws {
        app.launchArguments = ["--neuf"]
        app.launch()
        see(app.staticTexts["Retrouve la musique de ton PC"])
        photo("1-accueil")

        // Sans appareil photo : le code se tape, et le PC se trouve tout seul.
        let known = ((try pc("phone") as? [String: Any])?["devices"] as? [Any])?.count ?? 0
        tap("Entrer un code à la main")
        let code = try XCTUnwrap(try invitation()["code"] as? String)
        let field = app.textFields["Code"]
        see(field)
        field.tap()
        field.typeText(code.lowercased())
        photo("2-code")
        tap("Se relier")
        let album = button("Album Marée haute, Nora Velin")
        see(album)
        until("les pochettes") { usleep(700_000); return true }
        photo("3-musique")
        let devices = (try pc("phone") as? [String: Any])?["devices"] as? [[String: Any]]
        XCTAssertEqual(devices?.count, known + 1)

        // Un album s'enchaîne tout seul : MP3, FLAC, puis Vorbis, que l'iPhone ne sait pas lire sans aide.
        open("Marée haute, Nora Velin")
        see(button("Tout lire"))
        until("la pochette et sa lueur") { usleep(2_500_000); return true }
        photo("4-album")
        button("Tout lire").tap()
        until("la lecture") { self.playing == "Premier rivage" && self.isPlaying }
        listen(to: ["Premier rivage", "Sel et lumière", "Les bouées"])

        // Un long morceau, pour le grand lecteur.
        app.navigationBars.buttons.firstMatch.tap()
        open("Cercle lent, Oriane K")
        tap("Tout lire")
        until("la lecture") { self.playing == "Spirale" && self.isPlaying }
        any("petit lecteur").tap()
        see(app.buttons["lire grand"])
        tap("Ajouter aux favoris")
        let bar = any("position")
        bar.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3)).tap()
        until("le milieu du morceau") { let v = bar.value as? String ?? ""; return v.hasPrefix("0:4") }
        usleep(900_000)
        photo("5-lecture")
        until("le favori arrive sur le PC") { ((try? self.tracks()) ?? []).contains { $0["title"] as? String == "Spirale" && $0["favorite"] is Int } }
        // Le moteur de son d'iOS redémarre, ce qui arrive parfois : la musique reprend au même endroit.
        tell("panne")
        usleep(1_500_000)
        let after = bar.value as? String ?? ""
        until("la musique repart, au même endroit") {
            let v = bar.value as? String ?? ""
            return v != after && !v.hasPrefix("0:0") && self.app.buttons["lire grand"].label == "Pause"
        }
        app.buttons["lire grand"].tap()
        // En pause, une coupure du réseau ne fait rien repartir tout seul. Et la lecture reprend au même endroit.
        until("la pause") { self.app.buttons["lire grand"].label != "Pause" }
        let paused = bar.value as? String ?? ""
        tell("coupure")
        usleep(3_000_000)
        XCTAssertNotEqual(app.buttons["lire grand"].label, "Pause", "la musique est repartie toute seule")
        XCTAssertEqual(bar.value as? String, paused, "la place est gardée")
        app.buttons["lire grand"].tap()
        until("elle repart de là") {
            let v = bar.value as? String ?? ""
            return v != paused && !v.hasPrefix("0:0") && self.app.buttons["lire grand"].label == "Pause"
        }
        app.buttons["lire grand"].tap()
        tap("Fermer le lecteur")

        // Chercher, sans accents.
        tap("Recherche")
        let search = app.textFields["Chercher"]
        see(search)
        search.tap()
        search.typeText("ete")
        see(button("Été double, Solane"))
        usleep(500_000)
        photo("6-recherche")
        app.swipeDown()

        // Garder un album, puis éteindre le PC.
        tap("Musique")
        app.navigationBars.buttons.firstMatch.tap()
        open("Marée haute, Nora Velin")
        tap("Télécharger")
        see(button("Téléchargé"))
        tap("Téléchargés")
        see(app.staticTexts["Espace utilisé"])
        usleep(500_000)
        photo("7-telecharges")
        try pc("phone_close")
        tap("Connexion")
        tap("Actualiser ma musique")
        until("le PC est parti") { self.any("état").label.contains("répond pas") }
        photo("8-connexion")
        tap("Musique")
        tap("Tout lire")
        until("la lecture sans le PC") { self.playing == "Premier rivage" && self.isPlaying }
        until("le Vorbis aussi, sans le PC") { self.playing == "Les bouées" && self.isPlaying }
        photo("9-hors-ligne")

        // Le PC revient : l'iPhone le retrouve seul.
        tap("Connexion")
        until("l'iPhone sait que le PC est parti") { self.any("état").label.contains("répond pas") }
        try pc("phone_open")
        print("MESURE|le PC rouvre : \(((try? pc("phone")) as? [String: Any])?["port"] ?? "?")")
        let back = Date()
        see(button("Actualiser ma musique"))
        print("MESURE|PC retrouvé en \(String(format: "%.1f", Date().timeIntervalSince(back))) s, sans rien toucher")

        // Une version plus récente existe : le PC l'apprend, et l'iPhone le dit.
        let mine = try XCTUnwrap(((try pc("phone") as? [String: Any])?["devices"] as? [[String: Any]])?.last?["app"] as? String, "l'iPhone dit sa version")
        XCTAssertEqual(mine.split(separator: ".").count, 3, mine)
        XCTAssertFalse(any("nouvelle version").exists)
        publish("99.0.0")
        try pc("update_look")
        tap("Actualiser ma musique")
        see(any("nouvelle version"))
        photo("10-nouvelle-version")
        XCTAssertEqual(((try pc("phone") as? [String: Any])?["devices"] as? [[String: Any]])?.last?["old"] as? Bool, true)
        publish("0.0.1")
        try pc("update_look")

        // Fermée puis rouverte, l'appli se retrouve comme on l'a laissée. Même si iOS l'ouvre avant que ses fichiers soient lisibles.
        app.terminate()
        app.launchArguments = ["--expire", "--scelle"]
        app.launch()
        see(album)
        XCTAssertTrue(any("petit lecteur").waitForExistence(timeout: 10))
        XCTAssertFalse(isPlaying, "la musique ne démarre pas toute seule")
        // Et si Apple s'apprête à l'arrêter, elle le dit.
        tap("Connexion")
        see(any("signature"))
        usleep(600_000)
        photo("16-signature")
    }

    /// Raconte à l'appli ce qu'un simulateur ne sait pas provoquer.
    private func tell(_ what: String) {
        CFNotificationCenterPostNotification(CFNotificationCenterGetDarwinNotifyCenter(), CFNotificationName("app.musique.iphone.\(what)" as CFString), nil, nil, true)
    }

    /// Le faux GitHub annonce ce numéro.
    private func publish(_ version: String) {
        var r = URLRequest(url: URL(string: "http://127.0.0.1:4970/\(version)")!)
        r.httpMethod = "POST"
        let done = expectation(description: version)
        URLSession.shared.dataTask(with: r) { _, _, _ in done.fulfill() }.resume()
        wait(for: [done], timeout: 15)
    }

    // MARK: Hors de chez soi

    /// Ce que le faux hébergeur a vu, ou ce qu'on lui demande d'imiter.
    private func host(_ what: String = "etat") throws -> [String: Any] {
        var r = URLRequest(url: URL(string: "http://127.0.0.1:4950/essai/\(what)")!)
        r.httpMethod = "POST"
        let done = expectation(description: what)
        var out: [String: Any]?
        URLSession.shared.dataTask(with: r) { d, _, _ in
            out = d.flatMap { try? JSONSerialization.jsonObject(with: $0) } as? [String: Any]
            done.fulfill()
        }.resume()
        wait(for: [done], timeout: 15)
        return try XCTUnwrap(out, "l'hébergeur ne répond pas")
    }

    /// Le PC est éteint : la musique vient du web, se télécharge de là, et ce qui est téléchargé marche sans rien.
    func testFarFromHome() throws {
        app.launchArguments = ["--neuf"]
        app.launch()
        see(app.staticTexts["Retrouve la musique de ton PC"])
        XCUIDevice.shared.system.open(URL(string: try XCTUnwrap(try invitation()["link"] as? String))!)
        see(button("Album Marée haute, Nora Velin"))

        // Le PC met tout en ligne, et l'iPhone reçoit sa clé.
        try pc("web_link", ["id": "0035a1b2c3d4e5f0000000001", "secret": "K003essaiEssaiEssaiEssaiEssaiEs"])
        until("tout est en ligne", 60) { let w = (try? self.pc("web")) as? [String: Any]; return w?["done"] as? Int == 21 && w?["sending"] as? Bool == false }
        tap("Connexion")
        tap("Actualiser ma musique")
        let online = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS '21 titres en ligne'")).firstMatch
        until("l'iPhone sait que tout est en ligne", 60) {
            if online.exists { return true }
            let again = self.button("Actualiser ma musique")
            if again.exists && again.isHittable { again.tap() }
            usleep(1_500_000)
            return false
        }

        // Le PC s'éteint, et personne ne le dit à l'iPhone : le morceau touché vient quand même, du web.
        try pc("phone_close")
        let before = (try host()["log"] as? [String])?.count ?? 0
        tap("Musique")
        open("Deux lunes, Milo Sand")
        tap("Tout lire")
        let asked0 = Date()
        until("la lecture") { self.playing == "Éclipse" && self.isPlaying }
        listen(to: ["Éclipse", "Orbite basse", "Apogée"])
        print("MESURE|PC éteint : l'album entier est venu du web en \(String(format: "%.1f", Date().timeIntervalSince(asked0))) s")
        tap("Connexion")
        until("l'iPhone dit d'où vient la musique") { self.any("état").label.contains("Depuis le web") }
        photo("14-hors-de-chez-soi")
        tap("Musique")
        let asked = Set((try host()["log"] as? [String] ?? []).dropFirst(before).filter { $0.hasPrefix("GET morceaux/") })
        XCTAssertEqual(asked.count, 3, "chaque morceau vient du web : \(asked)")

        // Ce que l'on change loin du PC se voit déjà, et attendra son retour.
        any("petit lecteur").tap()
        see(app.buttons["lire grand"])
        tap("Ajouter aux favoris")
        tap("Fermer le lecteur")

        // Un album téléchargé depuis le web s'écoute ensuite sans PC ni web.
        app.navigationBars.buttons.firstMatch.tap()
        open("Jardin d'hiver, Ana Corail")
        tap("Télécharger")
        see(button("Téléchargé"))
        tap("Téléchargés")
        see(app.staticTexts["Espace utilisé"])
        see(app.switches.firstMatch)
        usleep(500_000)
        photo("15-telecharges-du-web")
        _ = try host("panne")
        tap("Musique")
        tap("Tout lire")
        until("la lecture sans rien") { self.playing == "Serre chaude" && self.isPlaying }
        listen(to: ["Serre chaude", "Bouture", "Lierre", "Rosée"])
        _ = try host("normal")

        // Le PC revient : l'iPhone le préfère, et lui dit ce qui a changé.
        try pc("phone_open")
        tap("Connexion")
        see(button("Actualiser ma musique"))
        until("le favori arrive sur le PC") { ((try? self.tracks()) ?? []).contains { $0["title"] as? String == "Éclipse" && $0["favorite"] is Int } }
    }

    /// Le QR code lu par l'appareil photo de l'iPhone ouvre l'appli, qui se relie toute seule.
    func testLinkFromTheCamera() throws {
        // Et avec le verre d'avant iOS 26.
        app.launchArguments = ["--neuf", "--ancien"]
        app.launch()
        see(app.staticTexts["Retrouve la musique de ton PC"])
        let link = try XCTUnwrap(try invitation()["link"] as? String)
        XCUIDevice.shared.system.open(URL(string: link)!)
        let allow = XCUIApplication(bundleIdentifier: "com.apple.springboard").buttons["Open"]
        if allow.waitForExistence(timeout: 3) { allow.tap() }
        see(button("Album Marée haute, Nora Velin"))

        usleep(900_000)
        photo("11-ancien-verre")
        // Sur le PC, quelqu'un vient de corriger les étiquettes d'un morceau : il n'a plus la même taille, et l'iPhone ne le sait pas encore.
        let music = try XCTUnwrap(ProcessInfo.processInfo.environment["MUSIQUE"])
        let fixed = try FileHandle(forWritingTo: URL(fileURLWithPath: music).appendingPathComponent("Les Arcades/Porte du sud/04 Brique après brique.mp3"))
        try fixed.seekToEnd()
        try fixed.write(contentsOf: Data("TAG".utf8) + Data(count: 125))
        try fixed.close()
        // FLAC, Vorbis, Opus et MP3, l'un après l'autre.
        open("Porte du sud, Les Arcades")
        tap("Tout lire")
        until("la lecture") { self.playing == "Midi aux arcades" && self.isPlaying }
        listen(to: ["Midi aux arcades", "Ocre", "La place vide", "Brique après brique"])
        any("petit lecteur").tap()
        see(app.buttons["lire grand"])
        usleep(1_500_000)
        photo("12-lecture")
        any("à suivre").tap()
        see(app.staticTexts["À suivre"])
        usleep(900_000)
        photo("13-file")
        tap("Fermer")
        tap("Fermer le lecteur")
        app.navigationBars.buttons.firstMatch.tap()

        // Une playlist créée ici apparaît sur le PC.
        tap("Playlists")
        tap("Créer une playlist")
        let name = app.alerts.textFields.firstMatch
        see(name)
        name.typeText("Du soir")
        app.alerts.buttons["Créer"].tap()
        see(app.staticTexts["Encore vide"])
        until("la playlist sur le PC") { ((try? self.pc("library") as? [String: Any])??["playlists"] as? [[String: Any]])?.contains { $0["name"] as? String == "Du soir" } ?? false }
        photo("10-playlist")
    }
}
