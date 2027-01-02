//! Un faux yt-dlp, pour les essais : les mêmes mots, les mêmes fichiers, sans internet. Il ne fait pas partie de l'application.
//! Le numéro de la vidéo dit ce qu'il doit imiter.
use serde_json::json;
use std::{fs, io::Write, path::Path, thread::sleep, time::Duration};

fn say(s: String) {
    println!("{s}");
    std::io::stdout().flush().unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let url = args.last().cloned().unwrap_or_default();
    // Ce que Platine promet de toujours demander.
    assert!(args.contains(&"--ignore-config".into()) && args[args.len() - 2] == "--", "{args:?}");
    if args.contains(&"--flat-playlist".into()) {
        if url.ends_with("PLperdue_perdue") {
            eprintln!("ERROR: [youtube:tab] PLperdue_perdue: YouTube said: The playlist does not exist.");
            std::process::exit(1);
        }
        // Celle-ci est si longue que YouTube s'en agace en chemin.
        let third = if url.ends_with("PLlongue_longue") { ("freine00001", "Solane - Juillet encore") } else { ("privee00001", "[Private video]") };
        for (id, title) in [("liste000001", "Solane - Mars en été (Clip officiel)"), ("liste000002", "Solane - Piscine vide"), third, ("liste000003", "Solane - Septembre non")].into_iter().take(if third.0 == "freine00001" { 4 } else { 3 }) {
            say(format!("PLATINE-LISTE|{}", json!({ "id": id, "title": title })));
        }
        return;
    }
    let id = url.split("v=").last().unwrap();
    let fail = |why: &str| {
        eprintln!("ERROR: [youtube] {id}: {why}");
        std::process::exit(1);
    };
    match &id[..6] {
        "privee" => fail("Private video. Sign in if you've been granted access to this video"),
        "freine" => fail("Video unavailable. This content isn’t available, try again later. The current session has been rate-limited by YouTube for up to an hour."),
        "casse0" => fail("Unable to extract player response; please report this issue on https://github.com/yt-dlp/yt-dlp/issues"),
        "direct" => return say("[download] Un direct does not pass filter (!is_live), skipping ..".into()),
        _ => {}
    }
    let (title, track, artists, album) = match id {
        "connu000001" => ("Marée basse", Some("Marée basse"), vec!["Nora Velin", "Solane"], Some("Marée basse")),
        "liste000001" => ("Solane - Mars en été (Clip officiel)", None, vec![], None),
        "liste000002" => ("Solane - Piscine vide", None, vec![], None),
        "liste000003" => ("Solane - Septembre non", None, vec![], None),
        _ => ("Ana Corail - Neige d'avril: la suite? (Official Video) [4K]", None, vec![], None),
    };
    if !id.starts_with("muette") {
        say(format!("PLATINE-INFO|{}", json!({ "title": title, "channel": "Une chaîne", "uploader": "Une chaîne", "track": track, "artist": null, "artists": artists, "album": album, "release_year": album.map(|_| 2024), "duration": 3.0 })));
    }
    let dir = after("-P").unwrap();
    let steps = if id.starts_with("lent") { 100 } else { 4 };
    for i in 0..=steps {
        say(format!("PLATINE-PART|{}|NA|{}.5", i * 1000, steps * 1000));
        sleep(Duration::from_millis(if steps > 4 { 100 } else { 15 }));
    }
    let to = Path::new(&dir).join("son.m4a");
    fs::write(&to, include_bytes!("../tests/liens/fragments.m4a")).unwrap();
    image::RgbImage::from_fn(1280, 720, |x, _| if (280..1000).contains(&x) { image::Rgb([40, 90, 200]) } else { image::Rgb([10, 10, 10]) }).save(Path::new(&dir).join("son.png")).unwrap();
    say(format!("PLATINE-FICHIER|{}", json!(to)));
}
