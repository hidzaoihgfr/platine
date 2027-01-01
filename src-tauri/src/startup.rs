//! Démarrer avec Windows, sans fenêtre : l'iPhone peut écouter dès que le PC est allumé.
use windows_registry::{Result, CURRENT_USER};

/// Ce que Windows ajoute à l'adresse de Platine en la lançant.
pub const FLAG: &str = "--discret";
/// Le même nom que le produit : en partant, le programme de désinstallation l'efface.
const NAME: &str = "Platine";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Ce que le gestionnaire des tâches a coupé.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub fn is_on() -> bool {
    let set = CURRENT_USER.open(RUN).and_then(|k| k.get_string(NAME)).is_ok();
    // Un premier octet impair veut dire « désactivé ».
    let cut = CURRENT_USER.open(APPROVED).and_then(|k| k.get_value(NAME)).is_ok_and(|v| v.first().is_some_and(|b| b & 1 == 1));
    set && !cut
}

pub fn set(on: bool) -> Result<()> {
    let run = CURRENT_USER.create(RUN)?;
    if !on {
        return if run.get_value(NAME).is_ok() { run.remove_value(NAME) } else { Ok(()) };
    }
    let exe = std::env::current_exe().map_err(|_| windows::core::Error::empty())?;
    run.set_string(NAME, format!("\"{}\" {FLAG}", exe.display()))?;
    // La demande vient d'ici : elle l'emporte sur un ancien refus.
    if let Ok(k) = CURRENT_USER.create(APPROVED) {
        let _ = k.remove_value(NAME);
    }
    Ok(())
}
