//! Le pare-feu de Windows. La première fois que Platine attend un iPhone, Windows demande s'il faut l'autoriser.
//! Si la question est passée inaperçue, ou si la réponse était non, Platine le dit et propose de réparer.
use std::{os::windows::process::CommandExt, process::Command};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED},
        NetworkManagement::WindowsFirewall::{INetFwPolicy2, NetFwPolicy2, NET_FW_PROFILE_TYPE2},
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
            Threading::{GetExitCodeProcess, WaitForSingleObject},
        },
        UI::{
            Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
            WindowsAndMessaging::SW_HIDE,
        },
    },
};
use windows_registry::LOCAL_MACHINE;

/// Platine se relance ainsi, avec les droits d'administrateur, juste le temps d'écrire la règle.
pub const FLAG: &str = "--autoriser-iphone";
const RULES: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
/// Domaine, privé, public.
const PROFILES: [(i32, &str); 3] = [(1, "Domain"), (2, "Private"), (4, "Public")];

/// Un fil neuf à chaque fois : Windows y prend ses habitudes, et ne les laisse pas aux autres.
fn apart<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        f()
    })
    .join()
    .ok()
}

/// Vrai si Windows laisse entrer un iPhone sur le réseau où est ce PC. Dans le doute aussi : mieux vaut ne rien dire.
pub fn is_open() -> bool {
    apart(|| state().unwrap_or(true)).unwrap_or(true)
}

fn state() -> windows::core::Result<bool> {
    let policy: INetFwPolicy2 = unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)? };
    let here = unsafe { policy.CurrentProfileTypes()? };
    let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().to_lowercase();
    let (mut allowed, mut blocked) = (0, 0);
    for (_, value) in LOCAL_MACHINE.open(RULES)?.values()? {
        let Ok(rule) = String::try_from(value) else { continue };
        let Some((allows, profiles)) = about(&rule, &exe) else { continue };
        *(if allows { &mut allowed } else { &mut blocked }) |= profiles;
    }
    Ok(PROFILES.iter().filter(|(p, _)| here & p != 0).any(|&(p, _)| {
        let off = unsafe { policy.get_FirewallEnabled(NET_FW_PROFILE_TYPE2(p)) }.is_ok_and(|on| !on.as_bool());
        off || allowed & !blocked & p != 0
    }))
}

/// « v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|Profile=Private|App=C:\…\platine.exe|… » : autorise ou bloque Platine, et sur quels réseaux.
fn about(rule: &str, exe: &str) -> Option<(bool, i32)> {
    let all = |name: &str| rule.split('|').filter_map(|p| p.split_once('=')).filter(|(k, _)| *k == name).map(|(_, v)| v.to_string()).collect::<Vec<_>>();
    let is = |name: &str, value: &str| all(name).iter().any(|v| v.eq_ignore_ascii_case(value));
    if !is("Active", "TRUE") || !is("Dir", "In") || !all("App").iter().any(|a| a.to_lowercase() == exe) {
        return None;
    }
    // Sans réseau précisé, la règle vaut partout.
    let profiles = match all("Profile") {
        p if p.is_empty() => 7,
        p => PROFILES.iter().filter(|(_, name)| p.iter().any(|x| x.eq_ignore_ascii_case(name))).map(|(bit, _)| bit).sum(),
    };
    Some((is("Action", "Allow"), profiles))
}

/// Demande à Windows, qui demande à la personne.
pub fn allow() -> Result<(), String> {
    apart(|| {
        let exe = HSTRING::from(std::env::current_exe().unwrap_or_default().as_path());
        let flag = HSTRING::from(FLAG);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(flag.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() { "Windows attendait ton accord : clique sur « Oui » dans sa fenêtre." } else { "Windows n'a pas pu autoriser Platine." }.to_string());
        }
        let mut code = 1;
        unsafe {
            WaitForSingleObject(info.hProcess, 60_000);
            let _ = GetExitCodeProcess(info.hProcess, &mut code);
            let _ = CloseHandle(info.hProcess);
        }
        if code == 0 { Ok(()) } else { Err("Windows n'a pas pu autoriser Platine.".into()) }
    })
    .unwrap_or_else(|| Err("Windows n'a pas pu autoriser Platine.".into()))
}

/// Dans le Platine relancé en administrateur : efface les refus, puis laisse entrer les appareils du même réseau, et eux seuls.
pub fn write_rule() -> i32 {
    const NO_WINDOW: u32 = 0x0800_0000;
    let Ok(exe) = std::env::current_exe() else { return 1 };
    let program = format!("program={}", exe.display());
    let netsh = |args: &[&str]| {
        let tool = std::env::var("SystemRoot").map_or("netsh.exe".into(), |r| format!(r"{r}\System32\netsh.exe"));
        Command::new(tool).args(["advfirewall", "firewall"]).args(args).arg(&program).creation_flags(NO_WINDOW).status().is_ok_and(|s| s.success())
    };
    netsh(&["delete", "rule", "name=all", "dir=in"]);
    i32::from(!netsh(&["add", "rule", "name=Platine", "dir=in", "action=allow", "protocol=TCP", "profile=any", "remoteip=localsubnet"]))
}

#[cfg(test)]
mod tests {
    use super::about;

    #[test]
    fn rules() {
        let exe = r"c:\users\jean dupont\appdata\local\platine\platine.exe";
        let app = r"App=C:\Users\Jean Dupont\AppData\Local\Platine\platine.exe";
        assert_eq!(about(&format!("v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|Profile=Private|Profile=Public|{app}|Name=Platine|"), exe), Some((true, 6)));
        assert_eq!(about(&format!("v2.33|Action=Block|Active=TRUE|Dir=In|Protocol=6|Profile=Public|{app}|Name=Platine|"), exe), Some((false, 4)));
        assert_eq!(about(&format!("v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|{app}|Name=Platine|"), exe), Some((true, 7)));
        for other in [format!("v2.33|Action=Allow|Active=FALSE|Dir=In|{app}|"), format!("v2.33|Action=Allow|Active=TRUE|Dir=Out|{app}|"), r"v2.33|Action=Allow|Active=TRUE|Dir=In|App=C:\autre.exe|".into(), "n'importe quoi".into()] {
            assert_eq!(about(&other, exe), None, "{other}");
        }
    }
}
