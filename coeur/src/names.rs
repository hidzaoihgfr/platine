//! Ce qu'un nom de fichier raconte, quand le morceau ne dit rien de lui-même.

#[derive(Debug, Default, PartialEq)]
pub struct Guess {
    pub artist: Option<String>,
    pub title: String,
    pub track: Option<u32>,
}

/// Les tirets qui séparent l'artiste du titre, toujours entourés d'espaces.
const DASHES: [&str; 3] = [" - ", " – ", " — "];

pub fn guess(stem: &str) -> Guess {
    let mut s = stem.trim().to_string();
    if !s.contains(' ') && s.contains('_') {
        s = s.replace('_', " ");
    }
    let s = without_video_id(s.trim());
    let (track, rest) = leading_number(s);
    for dash in DASHES {
        if !rest.contains(dash) {
            continue;
        }
        let parts: Vec<&str> = rest.split(dash).map(str::trim).filter(|p| !p.is_empty()).collect();
        if parts.len() < 2 {
            break;
        }
        // « Artiste - Album - 03 - Titre » : le numéro du milieu annonce le titre.
        if let Some(i) = (1..parts.len() - 1).rev().find(|&i| parts[i].len() <= 3 && parts[i].parse::<u32>().is_ok()) {
            return Guess { artist: Some(parts[0].into()), title: parts[i + 1..].join(" - "), track: parts[i].parse().ok() };
        }
        return Guess { artist: Some(parts[0].into()), title: parts[1..].join(" - "), track };
    }
    Guess { artist: None, title: if rest.is_empty() { s.into() } else { rest.into() }, track }
}

/// « Titre [dQw4w9WgXcQ] » : l'identifiant qu'ajoutent les outils de téléchargement de vidéos.
fn without_video_id(s: &str) -> &str {
    if let Some((before, id)) = s.strip_suffix(']').and_then(|t| t.rsplit_once('[')) {
        let id_like = id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if id_like && !before.trim().is_empty() {
            return before.trim_end();
        }
    }
    s
}

/// « 01 - Titre », « 01. Titre », « 01 Titre », « 1-01 Titre ». « 99 Luftballons » reste entier.
fn leading_number(s: &str) -> (Option<u32>, &str) {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 3 {
        return (None, s);
    }
    let (n, rest) = s.split_at(digits);
    // Disque et piste : « 1-01 ».
    if digits == 1 {
        if let Some(r) = rest.strip_prefix(['-', '.']) {
            let d = r.bytes().take_while(u8::is_ascii_digit).count();
            if d == 2 && r[d..].starts_with([' ', '.', '-', '_']) {
                return (r[..d].parse().ok(), r[d..].trim_start_matches([' ', '.', '-', '_']));
            }
        }
    }
    let after = rest.trim_start();
    let marked = after.starts_with(['-', '.', ')', '_', '–']) && after.chars().nth(1).is_some_and(|c| c == ' ' || rest.starts_with(' ') || !c.is_ascii_digit());
    if marked || (n.starts_with('0') && rest.starts_with(' ')) {
        let r = after.trim_start_matches(['-', '.', ')', '_', '–', ' ']);
        if !r.is_empty() {
            return (n.parse().ok(), r);
        }
    }
    (None, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(stem: &str, artist: Option<&str>, title: &str, track: Option<u32>) {
        assert_eq!(guess(stem), Guess { artist: artist.map(Into::into), title: title.into(), track }, "{stem}");
    }

    #[test]
    fn file_names() {
        check("Daft Punk - One More Time", Some("Daft Punk"), "One More Time", None);
        check("01 - Intro", None, "Intro", Some(1));
        check("01. Intro", None, "Intro", Some(1));
        check("01 Intro", None, "Intro", Some(1));
        check("1-07 Le titre", None, "Le titre", Some(7));
        check("03 - Air - La femme d'argent", Some("Air"), "La femme d'argent", Some(3));
        check("Air - Moon Safari - 03 - Kelly", Some("Air"), "Kelly", Some(3));
        check("99 Luftballons", None, "99 Luftballons", None);
        check("50 Cent - In da Club", Some("50 Cent"), "In da Club", None);
        check("1999", None, "1999", None);
        check("7", None, "7", None);
        check("Jay-Z", None, "Jay-Z", None);
        check("un_titre_collé", None, "un titre collé", None);
        check("Clip officiel [dQw4w9WgXcQ]", None, "Clip officiel", None);
        check("Morceau [Remix 2020]", None, "Morceau [Remix 2020]", None);
        check("3.14", None, "3.14", None);
        check("12 - ", None, "12 -", None);
        check("été – Solane", Some("été"), "Solane", None);
        check("", None, "", None);
    }
}
