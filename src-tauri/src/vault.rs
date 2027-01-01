//! Le coffre de Windows : ce qu'il ferme ne s'ouvre que sur ce PC, et pour la même personne.
use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB},
};

pub struct Windows;

impl coeur::Vault for Windows {
    fn seal(&self, secret: &[u8]) -> Option<Vec<u8>> {
        run(secret, |from, to| unsafe { CryptProtectData(from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, to) })
    }
    fn unseal(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        run(sealed, |from, to| unsafe { CryptUnprotectData(from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, to) })
    }
}

fn run(data: &[u8], job: impl Fn(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> windows::core::Result<()>) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut to = CRYPT_INTEGER_BLOB::default();
    job(&from, &mut to).ok()?;
    // Windows a réservé la place de sa réponse : c'est à nous de la rendre.
    let out = unsafe { std::slice::from_raw_parts(to.pbData, to.cbData as usize) }.to_vec();
    unsafe { LocalFree(Some(HLOCAL(to.pbData.cast()))) };
    Some(out)
}
