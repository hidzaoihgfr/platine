//! Une erreur est une phrase que l'on peut montrer telle quelle.
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);
pub type Res<T> = Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Error(s.into())
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error(format!("La bibliothèque ne répond pas ({e})."))
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        if is_full(&e) { "Il n'y a plus de place sur ce disque.".into() } else { Error(format!("Le disque ne répond pas ({e}).")) }
    }
}
pub fn is_full(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded)
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error(format!("Demande incomprise ({e})."))
    }
}
