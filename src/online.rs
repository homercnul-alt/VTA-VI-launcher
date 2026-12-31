//! « EN LIGNE » : SixM, the multiplayer platform (PlaySixM). SixM is its own launcher: it signs the player
//! in, prepares its own copy of the emulator and joins the server, so this only finds it and starts it.
//! Its installer puts it in `%LOCALAPPDATA%\Programs\SixM Launcher` (0.2.44) and records `InstallLocation` under
//! an Uninstall key of HKCU named « SixM Launcher » (« SixM » in its source); `sixm=` in the ini overrides both.

use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};

/// Where SixM's installer and its releases are.
pub const DOWNLOAD_PAGE: &str = "https://github.com/PlaySixM/launcher/releases/latest";

const EXE: &str = "SixM.exe";
/// Its folders under `%LOCALAPPDATA%\Programs`, and the names of its Uninstall entries.
const DEFAULT_DIRS: [&str; 2] = ["SixM Launcher", "SixM"];
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// SixM's launcher: the ini's choice if it names a file that exists, else the installed one.
pub fn sixm_exe(ini_choice: Option<&str>) -> Option<PathBuf> {
    let installed = installed_dirs();
    pick(ini_choice, &installed, local_app_data().as_deref())
}

/// The first of: the ini's choice (an exe or its folder), an installed folder, the default folder,
/// that holds an existing `SixM.exe`.
fn pick(ini_choice: Option<&str>, installed: &[PathBuf], local_app_data: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(choice) = ini_choice.map(str::trim).filter(|c| !c.is_empty()) {
        let p = PathBuf::from(choice);
        candidates.push(if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) { p } else { p.join(EXE) });
    }
    candidates.extend(installed.iter().map(|d| d.join(EXE)));
    if let Some(l) = local_app_data {
        for name in DEFAULT_DIRS {
            candidates.push(l.join("Programs").join(name).join(EXE));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn local_app_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `InstallLocation` of every HKCU Uninstall entry named like SixM's.
fn installed_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut key: HKEY = std::ptr::null_mut();
    let root = w(UNINSTALL);
    // SAFETY: a NUL-terminated subkey; the key is closed below.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, root.as_ptr(), 0, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return out;
    }
    for index in 0..4096u32 {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: an open key and a buffer of `len` characters.
        let r = unsafe {
            RegEnumKeyExW(
                key,
                index,
                name.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if r != ERROR_SUCCESS {
            break;
        }
        let sub = String::from_utf16_lossy(&name[..len as usize]);
        let path = format!(r"{UNINSTALL}\{sub}");
        if read_string(HKEY_CURRENT_USER, &path, "DisplayName").is_some_and(|n| DEFAULT_DIRS.contains(&n.trim()))
            && let Some(dir) = read_string(HKEY_CURRENT_USER, &path, "InstallLocation").filter(|d| !d.trim().is_empty())
        {
            out.push(PathBuf::from(dir.trim().trim_matches('"')));
        }
    }
    // SAFETY: opened above.
    unsafe { RegCloseKey(key) };
    out
}

/// A text value of the registry.
pub fn read_string(root: HKEY, subkey: &str, value: &str) -> Option<String> {
    let (sk, v) = (w(subkey), w(value));
    let mut len = 0u32;
    // SAFETY: NUL-terminated names; the first call only asks for the size.
    if unsafe {
        RegGetValueW(root, sk.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut len)
    } != ERROR_SUCCESS
        || len == 0
        || len > 64 * 1024
    {
        return None;
    }
    let mut buf = vec![0u16; (len as usize).div_ceil(2)];
    // SAFETY: a buffer of `len` bytes.
    if unsafe {
        RegGetValueW(root, sk.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
    } != ERROR_SUCCESS
    {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vta-online-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn finds_sixm_in_order() {
        let ini = dir("ini");
        let installed = dir("installed");
        let local = dir("local");
        let default = local.join("Programs").join("SixM Launcher");
        std::fs::create_dir_all(&default).unwrap();

        assert_eq!(pick(None, &[installed.clone()], Some(&local)), None);

        std::fs::write(default.join(EXE), b"").unwrap();
        assert_eq!(pick(None, &[installed.clone()], Some(&local)), Some(default.join(EXE)));

        std::fs::write(installed.join(EXE), b"").unwrap();
        assert_eq!(pick(None, &[installed.clone()], Some(&local)), Some(installed.join(EXE)));

        std::fs::write(ini.join(EXE), b"").unwrap();
        let folder = ini.to_string_lossy().into_owned();
        assert_eq!(pick(Some(&folder), &[installed.clone()], Some(&local)), Some(ini.join(EXE)));
        let exe = ini.join(EXE).to_string_lossy().into_owned();
        assert_eq!(pick(Some(&exe), &[installed.clone()], Some(&local)), Some(ini.join(EXE)));
        // An ini choice that does not exist falls back to the installed one.
        assert_eq!(pick(Some(r"Z:\nowhere"), &[installed.clone()], Some(&local)), Some(installed.join(EXE)));

        for d in [ini, installed, local] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

#[cfg(test)]
mod here {
    /// On a PC with SixM installed: `cargo test --release -- --ignored finds_installed_sixm --nocapture`.
    #[test]
    #[ignore]
    fn finds_installed_sixm() {
        let found = super::installed_dirs();
        println!("installed: {found:?}");
        println!("exe: {:?}", super::sixm_exe(None));
        assert!(super::sixm_exe(None).is_some());
    }
}
