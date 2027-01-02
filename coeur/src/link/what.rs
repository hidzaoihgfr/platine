//! Ce que désigne un lien, et ce que YouTube dit d'une vidéo : de quoi remplir le titre et l'artiste comme on les écrirait soi-même.
use serde_json::Value;

#[derive(Debug, PartialEq, Clone)]
pub enum Target {
    Video(String),
    List(String),
}

fn is_name(s: &str, long: impl Fn(usize) -> bool) -> bool {
    long(s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// « https://youtu.be/… », « https://www.youtube.com/watch?v=… », « music.youtube.com »… Rien d'autre ne passe :
/// de ce que la personne colle, seul le numéro de la vidéo continue son chemin.
pub fn parse(text: &str) -> Option<Target> {
    let t = text.trim();
    let t = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(t);
    let (host, rest) = t.split_once('/')?;
    let host = host.to_lowercase();
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let query = query.split('#').next().unwrap_or_default();
    let get = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == k).map(|(_, v)| v);
    let video = |v: &str| is_name(v, |n| n == 11).then(|| Target::Video(v.into()));
    let first = path.split(['/', '#']).collect::<Vec<_>>();
    match host.trim_start_matches("www.") {
        "youtu.be" => video(first[0]),
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtube-nocookie.com" => match first[..] {
            // Une vidéo ouverte depuis une liste : c'est elle qu'on regarde.
            ["watch", ..] => get("v").and_then(video),
            ["playlist", ..] => get("list").filter(|l| is_name(l, |n| (10..=64).contains(&n))).map(|l| Target::List(l.into())),
            ["shorts" | "live" | "embed" | "v", v, ..] => video(v),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Debug, Default, PartialEq, Clone)]
pub struct What {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub year: Option<u32>,
}

/// Ce qui ne parle que de la vidéo, pas du morceau.
const NOISE: [&str; 52] = [
    "official", "officiel", "officielle", "oficial", "offizielles", "video", "vidéo", "videoclip", "clip", "audio", "music", "musique", "musical", "lyrics", "lyric", "paroles", "letra", "visualizer", "visualiser", "visualizador", "hd", "hq", "uhd", "4k",
    "8k", "1080p", "720p", "2160p", "60fps", "mv", "m/v", "pv", "full", "with", "avec", "en", "de", "la", "the", "and", "et", "sous-titres", "subtitles", "explicit",
    "remastered", "remaster", "vidéoclip", "son", "version", "traduction", "vostfr", "premiere",
];
/// Sans l'un de ces mots, « (with the band) » ou « (en la playa) » restent dans le titre.
const SURE: [&str; 31] = [
    "official", "officiel", "officielle", "oficial", "offizielles", "video", "vidéo", "videoclip", "clip", "audio", "lyrics", "lyric", "paroles", "letra", "visualizer", "visualiser", "visualizador", "hd", "hq", "uhd", "4k", "8k", "1080p", "720p", "2160p",
    "60fps", "mv", "m/v", "pv", "explicit", "vidéoclip",
];

fn is_noise(s: &str) -> bool {
    let words: Vec<String> = s.split(|c: char| c.is_whitespace() || c == ',').map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).filter(|w| !w.is_empty()).collect();
    !words.is_empty() && words.iter().all(|w| NOISE.contains(&w.as_str())) && words.iter().any(|w| SURE.contains(&w.as_str()))
}

fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(|c: char| c.is_whitespace() || "-–—|｜·•".contains(c)).to_string()
}

/// « Titre (Clip officiel) [4K] | Audio » : « Titre ».
pub fn clean(title: &str) -> String {
    let mut s = title.replace(['【', '［'], "[").replace(['】', '］'], "]").replace(['（'], "(").replace(['）'], ")");
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(a) = s[from..].find(open).map(|i| i + from) {
            let Some(b) = s[a..].find(close).map(|i| i + a) else { break };
            if is_noise(&s[a + 1..b]) {
                s.replace_range(a..b + 1, " ");
                from = a;
            } else {
                from = b + 1;
            }
        }
    }
    let parts: Vec<String> = s.replace(" // ", " | ").split(['|', '｜']).map(tidy).filter(|p| !p.is_empty()).collect();
    let noisy = parts.iter().any(|p| is_noise(p));
    // « Titre // Clip officiel // 2021 » : l'année ne compte pas non plus, à côté d'une mention de ce genre.
    let is_extra = |p: &String| is_noise(p) || (noisy && p.len() == 4 && p.bytes().all(|b| b.is_ascii_digit()));
    // Un morceau peut s'appeler « Audio » : ce qui reste seul est bien le titre.
    let kept: Vec<String> = if parts.iter().all(is_extra) { parts.into_iter().take(1).collect() } else { parts.into_iter().filter(|p| !is_extra(p)).collect() };
    let mut s = kept.join(" | ");
    // « Artiste - Titre - Official Video »
    while let Some((before, _)) = s.rsplit_once(" - ").filter(|(_, end)| is_noise(end)) {
        s = tidy(before);
    }
    // « Titre Official Video », sans rien autour.
    for end in ["official music video", "official video", "official audio", "official lyric video", "lyric video", "clip officiel", "vidéo officielle", "video oficial"] {
        let at = s.len().saturating_sub(end.len());
        if at > 0 && s.is_char_boundary(at) && s[at..].to_lowercase() == end && s[..at].ends_with(' ') {
            s = tidy(&s[..at]);
        }
    }
    if s.is_empty() { tidy(title) } else { s }
}

/// « Nora Velin - Topic », « NoraVelinVEVO » : « Nora Velin », « NoraVelin ».
fn channel(name: &str) -> String {
    let n = name.trim();
    let n = n.strip_suffix(" - Topic").or_else(|| n.strip_suffix("VEVO")).or_else(|| n.strip_suffix(" Official")).or_else(|| n.strip_suffix(" Officiel")).unwrap_or(n);
    tidy(n)
}

/// Le titre et l'artiste. Quand YouTube connaît le morceau, il les dit ; sinon, le nom de la vidéo les contient presque toujours.
pub fn read(v: &Value) -> What {
    let text = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty() && *s != "NA").map(String::from);
    let artists: Vec<String> = v["artists"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect();
    let by = channel(&text("channel").or_else(|| text("uploader")).unwrap_or_default());
    if let (Some(title), Some(artist)) = (text("track"), (!artists.is_empty()).then(|| artists.join("; ")).or_else(|| text("artist"))) {
        let year = v["release_year"].as_u64().map(|y| y as u32).filter(|y| (1000..3000).contains(y));
        return What { title, artist, album: text("album"), year };
    }
    let name = clean(&text("title").unwrap_or_default());
    let same = |a: &str, b: &str| {
        let bare = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        !a.is_empty() && bare(a) == bare(b)
    };
    for dash in [" - ", " – ", " — "] {
        if let Some((a, b)) = name.split_once(dash).map(|(a, b)| (tidy(a), tidy(b))).filter(|(a, b)| !a.is_empty() && !b.is_empty()) {
            // « Titre - Artiste », sur la chaîne de l'artiste.
            let (artist, title) = if same(&b, &by) && !same(&a, &by) { (b, a) } else { (a, b) };
            return What { title, artist, ..Default::default() };
        }
    }
    What { title: name, artist: by, ..Default::default() }
}

/// Un nom que Windows accepte. « AC/DC - T.N.T. » : « AC_DC - T.N.T ».
pub fn file_name(w: &What) -> String {
    let whole = if w.artist.is_empty() { w.title.clone() } else { format!("{} - {}", w.artist.replace("; ", ", "), w.title) };
    let safe: String = whole.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(120).collect();
    let safe = safe.trim().trim_end_matches(['.', ' ']).to_string();
    // « con », « com1 »… : Windows garde ces noms-là pour lui.
    let low = safe.to_lowercase();
    let reserved = ["con", "prn", "aux", "nul"].contains(&low.as_str()) || ["com", "lpt"].iter().any(|p| low.strip_prefix(p).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit()));
    if safe.is_empty() || reserved { format!("Son {safe}").trim().to_string() } else { safe }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// YouTube laisse écrire n'importe quoi dans un titre : aucun ne doit faire trébucher Platine, ni donner un fichier sans nom.
    #[test]
    fn any_title_at_all() {
        let bits = ["(", ")", "[", "]", " - ", " – ", "|", " // ", "é", "É", "à", "l", "C", "com", "1", "🎵", "日本", "İ", "ß", "’", "\"", "/", "\\", ":", "?", ".", " ", "  ", "\u{200b}", "Official Video", "Clip officiel", "audio", "HD", "feat. ", "2021", "con", "\n", "\0", "【", "】"];
        let mut x = 7u64;
        let mut roll = |n: usize| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 33) as usize % n
        };
        for _ in 0..200_000 {
            let mut say = |most: usize| (0..roll(most)).map(|_| bits[roll(bits.len())]).collect::<String>();
            let (title, channel, track) = (say(8), say(3), say(4));
            let w = read(&json!({ "title": title, "channel": channel, "track": track, "artist": channel }));
            let name = file_name(&w);
            assert!(!name.is_empty() && name.chars().count() <= 130 && !name.ends_with(['.', ' ']) && !name.contains(['/', '\\', ':', '?', '"', '\n', '\0']), "{title:?} {channel:?} {track:?} : {name:?}");
            assert!(title.trim().is_empty() || !w.title.is_empty() || !title.chars().any(char::is_alphanumeric), "{title:?} : {w:?}");
        }
    }

    #[test]
    fn links() {
        let v = |s: &str| Some(Target::Video(s.into()));
        for (text, want) in [
            ("https://www.youtube.com/watch?v=aqz-KE-bpKQ", v("aqz-KE-bpKQ")),
            (" http://youtube.com/watch?feature=share&v=aqz-KE-bpKQ&t=12s ", v("aqz-KE-bpKQ")),
            ("https://youtu.be/aqz-KE-bpKQ?si=abc", v("aqz-KE-bpKQ")),
            ("youtu.be/aqz-KE-bpKQ", v("aqz-KE-bpKQ")),
            ("https://music.youtube.com/watch?v=aqz-KE-bpKQ&list=RDAMVM", v("aqz-KE-bpKQ")),
            ("https://m.youtube.com/shorts/aqz-KE-bpKQ", v("aqz-KE-bpKQ")),
            ("https://www.youtube.com/live/aqz-KE-bpKQ#x", v("aqz-KE-bpKQ")),
            ("https://www.youtube.com/playlist?list=PLabcdefghijk_-1", Some(Target::List("PLabcdefghijk_-1".into()))),
            ("https://www.youtube.com/watch?v=court", None),
            ("https://www.youtube.com/@quelquun", None),
            ("https://www.youtube.com.pirate.fr/watch?v=aqz-KE-bpKQ", None),
            ("https://exemple.fr/?u=https://youtu.be/aqz-KE-bpKQ", None),
            ("https://youtu.be/aqz-KE-bpKQ--exec", None),
            ("--exec calc", None),
            ("Nora Velin", None),
            ("", None),
        ] {
            assert_eq!(parse(text), want, "{text}");
        }
    }

    #[test]
    fn titles() {
        for (from, want) in [
            ("Nora Velin - Marée haute (Official Music Video)", "Nora Velin - Marée haute"),
            ("Nora Velin - Marée haute [Clip officiel] [4K]", "Nora Velin - Marée haute"),
            ("Marée haute (Paroles / Lyrics)", "Marée haute"),
            ("Marée haute | Official Video | Nora Velin", "Marée haute | Nora Velin"),
            ("Marée haute (Live au Zénith)", "Marée haute (Live au Zénith)"),
            ("Marée haute (feat. Solane) (Audio)", "Marée haute (feat. Solane)"),
            ("Marée haute (Solane Remix) Official Video", "Marée haute (Solane Remix)"),
            ("Nora Velin - Marée haute - Official Audio", "Nora Velin - Marée haute"),
            ("【MV】Marée haute", "Marée haute"),
            ("Nora Velin - Marée haute // Clip officiel // 2021", "Nora Velin - Marée haute"),
            ("Nora Velin – Marée haute (Official Video Remastered)", "Nora Velin – Marée haute"),
            ("Nora Velin - Marée haute (Official Audio) ft. Solane, Milo Sand", "Nora Velin - Marée haute ft. Solane, Milo Sand"),
            ("Marée haute (Remastered 2011)", "Marée haute (Remastered 2011)"),
            ("Marée haute (Official Video [4K])", "Marée haute"),
            ("1999 | 2001", "1999 | 2001"),
            ("AC//DC", "AC//DC"),
            ("Video Games", "Video Games"),
            ("Audio (Official Audio)", "Audio"),
            ("(Official Video)", "(Official Video)"),
            ("Une parenthèse (jamais fermée", "Une parenthèse (jamais fermée"),
            ("(with the band) Marée", "(with the band) Marée"),
        ] {
            assert_eq!(clean(from), want, "{from}");
        }
    }

    #[test]
    fn what_it_is() {
        let w = |title: &str, artist: &str| What { title: title.into(), artist: artist.into(), ..Default::default() };
        // YouTube connaît le morceau.
        let known = json!({ "title": "Marée haute (Official)", "track": "Marée haute", "artists": ["Nora Velin", "Solane"], "album": "Marée haute", "release_year": 2021, "channel": "Nora Velin - Topic" });
        assert_eq!(read(&known), What { album: Some("Marée haute".into()), year: Some(2021), ..w("Marée haute", "Nora Velin; Solane") });
        for (title, channel, want) in [
            ("Nora Velin - Marée haute (Clip officiel)", "Un label", w("Marée haute", "Nora Velin")),
            ("Marée haute - Nora Velin", "NoraVelinVEVO", w("Marée haute", "Nora Velin")),
            ("Marée haute (Lyrics)", "Nora Velin - Topic", w("Marée haute", "Nora Velin")),
            ("Nora Velin – Marée haute – Live", "x", w("Marée haute – Live", "Nora Velin")),
            ("Jay-Z", "Jay-Z Official", w("Jay-Z", "Jay-Z")),
        ] {
            assert_eq!(read(&json!({ "title": title, "channel": channel, "track": null, "artists": [] })), want, "{title}");
        }
        assert_eq!(read(&json!({})), What::default());
    }

    #[test]
    fn names_windows_accepts() {
        let n = |artist: &str, title: &str| file_name(&What { title: title.into(), artist: artist.into(), ..Default::default() });
        assert_eq!(n("AC/DC", "T.N.T."), "AC_DC - T.N.T");
        assert_eq!(n("Un; Deux", "Quoi ?"), "Un, Deux - Quoi _");
        assert_eq!((n("", "CON"), n("", "..."), n("", "com1")), ("Son CON".to_string(), "Son".into(), "Son com1".into()));
        assert_eq!(n("é", &"x".repeat(300)).chars().count(), 120);
    }
}
