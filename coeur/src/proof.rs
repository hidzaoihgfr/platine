//! Comment un iPhone prouve qui il est, sans jamais envoyer de secret.
//!
//! Le PC montre un code, que l'iPhone lit avec son appareil photo : il ne passe pas par le Wi-Fi.
//! Les deux en tirent la même clé, chacun de son côté, puis chaque demande est signée avec elle.
//! Quelqu'un qui écouterait le réseau verrait passer des signatures, inutiles pour demander autre chose.
//! L'appli iPhone fait les mêmes calculs : `iphone/Sources/Modele/Preuve.swift`.
use chacha20poly1305::{aead::Aead, ChaCha20Poly1305};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

/// Sans I, L, O ni U : rien qui se confonde en le recopiant.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 16 signes de 5 bits : 80 bits, hors de portée même de quelqu'un qui aurait tout enregistré.
const LENGTH: usize = 16;

pub type Key = [u8; 32];

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("le hasard du système");
    b
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    (s.len().is_multiple_of(2) && s.is_ascii()).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect())?
}

pub fn new_code() -> String {
    random::<LENGTH>().iter().map(|b| ALPHABET[(b & 31) as usize] as char).collect()
}

/// « K7QX-M2PD-… » : plus facile à recopier.
pub fn spaced(code: &str) -> String {
    code.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

fn mac(key: &[u8], parts: &[&str]) -> Hmac<Sha256> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).expect("toute longueur convient");
    m.update(parts.join("\n").as_bytes());
    m
}

pub fn sign(key: &[u8], parts: &[&str]) -> String {
    hex(&mac(key, parts).finalize().into_bytes())
}

pub fn check(key: &[u8], parts: &[&str], signature: &str) -> bool {
    unhex(signature).is_some_and(|s| mac(key, parts).verify_slice(&s).is_ok())
}

/// La clé d'un appareil, tirée du code et de son identité.
pub fn device_key(code: &str, id: &str) -> Key {
    mac(code.as_bytes(), &["appareil", id]).finalize().into_bytes().into()
}

pub fn digest(body: &[u8]) -> String {
    hex(&Sha256::digest(body))
}

/// Chiffre un secret pour un seul appareil, avec une clé tirée de la sienne.
pub fn hide(key: &Key, secret: &[u8]) -> String {
    hide_with(key, random(), secret)
}
fn hide_with(key: &Key, nonce: [u8; 12], secret: &[u8]) -> String {
    let c = <ChaCha20Poly1305 as chacha20poly1305::KeyInit>::new(&mac(key, &["web"]).finalize().into_bytes());
    hex(&[&nonce[..], &c.encrypt(&nonce.into(), secret).expect("un court message")].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Valeurs calculées par un troisième programme. L'appli iPhone vérifie les mêmes : si l'un des deux change
    /// sa façon de faire, son essai échoue.
    #[test]
    fn same_as_the_iphone() {
        let (code, id) = ("K7QXM2PD9RTV4WYZ", "11111111-2222-3333-4444-555555555555");
        let key = device_key(code, id);
        assert_eq!(hex(&key), "9eb2d659f4baa732854a39bebae7e5a05a21446a420350f3299bf281de1b198f");
        assert_eq!(sign(code.as_bytes(), &["relier", id, "iPhone d'essai", "1798800000"]), "1afe87890f575d6a5484f0399b65c655472df210016c486929c90441f79f9748");
        assert_eq!(sign(code.as_bytes(), &["pc", id]), "5f6d696d5c255f2ed4dae63d5099964bc4fdb273b60e22b6b265000de60b2a0e");
        let empty = digest(b"");
        let s = sign(&key, &["GET", "/audio/12.mp3", "1798800000", &empty]);
        assert_eq!(s, "34b671ac814865ccaa7a4654e4d1a1b6615d1caf6525813817f13e50a5413067");
        assert!(check(&key, &["GET", "/audio/12.mp3", "1798800000", &empty], &s));
        for wrong in [["POST", "/audio/12.mp3", "1798800000", &empty], ["GET", "/audio/13.mp3", "1798800000", &empty], ["GET", "/audio/12.mp3", "1798800001", &empty], ["GET", "/audio/12.mp3", "1798800000", &digest(b"x")]] {
            assert!(!check(&key, &wrong, &s));
        }
        for bad in ["", "zz", "é", &s[1..], &s[2..]] {
            assert!(!check(&key, &["GET", "/audio/12.mp3", "1798800000", &empty], bad));
        }
    }

    /// Chiffré par une troisième bibliothèque. L'iPhone ouvre le même message dans ses essais.
    #[test]
    fn hides_like_the_others() {
        let key = device_key("K7QXM2PD9RTV4WYZ", "11111111-2222-3333-4444-555555555555");
        let sealed = hide_with(&key, std::array::from_fn(|i| i as u8), "clé d'essai".as_bytes());
        assert_eq!(sealed, "000102030405060708090a0b65cb017b4d742376c03209cf93eb44f4b9458d8c5d4c3b0baf7f50ed");
        assert_ne!(hide(&key, b"x"), hide(&key, b"x"), "jamais deux fois le même");
    }

    #[test]
    fn codes() {
        let c = new_code();
        assert!(c.len() == 16 && c.bytes().all(|b| ALPHABET.contains(&b)) && c != new_code());
        assert_eq!(spaced("K7QXM2PD9RTV4WYZ"), "K7QX-M2PD-9RTV-4WYZ");
    }
}
