//! The launcher's Mods window, its files: what larp and VODKA load when the game starts.
//!
//! - Native mods: every `.dll` and `.asi` in `mods\` beside the emulator (`vodka.exe`, `larp.exe`),
//!   loaded before the title starts (VODKA `apps/larp/src/mods.rs`). A mod turned off keeps its
//!   file as `<name>.disabled`, as VODKA's own launcher does: the loader takes only `.dll` and
//!   `.asi`.
//! - VISE (the scripting loader VODKA detects): `vise_core.dll` with its `xinput1_4.dll` proxy beside
//!   the emulator, its plugins (`.asi`) and scripts (`.luau`) in the folders `vise.ini` names
//!   (`plugins_dir`, `scripts_dir`; `plugins` and `scripts` by default). Turned off: `<name>.off`,
//!   which VISE skips (VODKA `launcher/src-tauri/src/mods.rs`).
//!
//! Mods are added from a file (`.dll`, `.asi`, `.luau`) or an archive (`.zip`, `.7z`, `.rar`,
//! unpacked by Windows' `tar.exe`).

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

/// What a line of the list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A `.dll` or `.asi` in `mods\`.
    Native,
    /// VISE itself (its `xinput1_4.dll` proxy).
    Vise,
    /// A VISE plugin (`.asi`).
    VisePlugin,
    /// A VISE script (`.luau`).
    ViseScript,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Native => "mod",
            Kind::Vise => "VISE (chargeur de scripts)",
            Kind::VisePlugin => "plugin VISE",
            Kind::ViseScript => "script VISE",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The name the loader goes by (`ScriptHook.asi`), without the turned-off suffix.
    pub name: String,
    /// The file as it is now (with `.disabled` or `.off` when off).
    pub path: PathBuf,
    pub kind: Kind,
    pub enabled: bool,
}

/// The suffix a turned-off file of this kind carries.
fn off_suffix(kind: Kind) -> &'static str {
    match kind {
        Kind::Native => "disabled",
        Kind::Vise | Kind::VisePlugin | Kind::ViseScript => "off",
    }
}

const PROXY: &str = "xinput1_4.dll";
const VISE_CORE: &str = "vise_core.dll";

/// Files of the emulator's own runtime (and VISE's core): never taken as a mod, never toggled.
fn runtime_file(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "d3d12core.dll" | "d3d12sdklayers.dll" | "sdl3.dll" | "vise_core.dll" | "xinput1_4.dll" | "mfgunlocker.dll" | "winmm.dll"
    ) || ["nvngx_", "libxess", "libxell", "sl.", "amd_fidelityfx_"].iter().any(|p| name.starts_with(p))
}

fn ext_is(name: &str, ext: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// `name` and whether it is on: `X.asi.disabled` (or `.off`) is `X.asi`, off.
fn loaded_name(name: &str) -> (&str, bool) {
    match name.rsplit_once('.') {
        Some((base, suffix)) if suffix.eq_ignore_ascii_case("off") || suffix.eq_ignore_ascii_case("disabled") => (base, false),
        _ => (name, true),
    }
}

/// The files of `dir` whose loaded name has one of `exts`, as items of `kind`.
fn scan(dir: &Path, exts: &[&str], kind: Kind) -> Vec<Item> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut items: Vec<Item> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            let (name, enabled) = loaded_name(&file);
            (exts.iter().any(|x| ext_is(name, x)) && !runtime_file(name))
                .then(|| Item { name: name.to_owned(), path: e.path(), kind, enabled })
        })
        .collect();
    items.sort_by_key(|i| i.name.to_ascii_lowercase());
    items
}

/// The native mods folder of the emulator in `exe_dir`.
pub fn native_dir(exe_dir: &Path) -> PathBuf {
    exe_dir.join("mods")
}

/// VISE's folders when it is installed beside the emulator: (plugins, scripts), from `vise.ini`
/// (a missing or unusable value: the default folder).
fn vise_dirs(exe_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    if !exe_dir.join(VISE_CORE).is_file() {
        return None;
    }
    let ini = std::fs::read_to_string(exe_dir.join("vise.ini")).unwrap_or_default();
    let value = |key: &str, default: &str| -> PathBuf {
        let found = ini.trim_start_matches('\u{feff}').lines().find_map(|raw| {
            let line = raw.split([';', '#']).next().unwrap_or_default().trim();
            let (k, v) = line.split_once('=')?;
            k.trim().eq_ignore_ascii_case(key).then(|| v.trim().to_owned())
        });
        let rel = found.filter(|v| {
            !v.is_empty()
                && !v.starts_with(['/', '\\'])
                && !v.contains(':')
                && v.split(['/', '\\']).all(|p| p != ".." && !p.eq_ignore_ascii_case(".disabled"))
        });
        exe_dir.join(rel.as_deref().unwrap_or(default))
    };
    Some((value("plugins_dir", "plugins"), value("scripts_dir", "scripts")))
}

/// Everything the Mods window shows, for the emulator in `exe_dir`.
pub fn list(exe_dir: &Path) -> Vec<Item> {
    let mut items = scan(&native_dir(exe_dir), &["dll", "asi"], Kind::Native);
    if let Some((plugins, scripts)) = vise_dirs(exe_dir) {
        let proxy = [PROXY.to_owned(), format!("{PROXY}.off")].into_iter().map(|n| exe_dir.join(n)).find(|p| p.is_file());
        if let Some(path) = proxy {
            let enabled = path.file_name().is_some_and(|n| n.eq_ignore_ascii_case(PROXY));
            items.push(Item { name: "VISE".to_owned(), path, kind: Kind::Vise, enabled });
        }
        items.extend(scan(&plugins, &["asi"], Kind::VisePlugin));
        items.extend(scan(&scripts, &["luau"], Kind::ViseScript));
    }
    items
}

/// Turns `item` on or off by renaming its file; its new path.
pub fn set_enabled(item: &Item, on: bool) -> Result<PathBuf, String> {
    if item.enabled == on {
        return Ok(item.path.clone());
    }
    let dir = item.path.parent().ok_or("dossier introuvable")?;
    let file = if item.kind == Kind::Vise { PROXY.to_owned() } else { item.name.clone() };
    let to = if on { dir.join(&file) } else { dir.join(format!("{file}.{}", off_suffix(item.kind))) };
    if to.exists() {
        return Err(format!("{} existe déjà : enlève l'un des deux.", to.display()));
    }
    std::fs::rename(&item.path, &to).map_err(|e| format!("{} n'a pas pu être renommé : {e}", item.path.display()))?;
    Ok(to)
}

/// Copies `from` (a file or a folder's content) into `to`, replacing what is there; `keep` names
/// files (lowercase) already in `to` that stay as they are.
fn copy_into(from: &Path, to: &Path, keep: &[&str]) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_into(&entry.path(), &target, &[])?;
        } else {
            let lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if target.exists() && keep.contains(&lower.as_str()) {
                continue;
            }
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Every file under `dir` (folders walked to a bounded depth), in a stable order.
fn files_under(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        match e.file_type() {
            Ok(t) if t.is_dir() && depth > 0 => files_under(&e.path(), depth - 1, out),
            Ok(t) if t.is_file() => out.push(e.path()),
            _ => {}
        }
    }
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Adds the mod in `file` for the emulator in `exe_dir`; what was installed, for the message.
pub fn add(exe_dir: &Path, file: &Path) -> Result<String, String> {
    let name = name_of(file);
    if ext_is(&name, "dll") || ext_is(&name, "asi") {
        if runtime_file(&name) {
            return Err(format!(
                "{name} est un fichier du runtime ou de VISE, pas un mod : ajoute l'archive complète du mod à la place."
            ));
        }
        let dir = native_dir(exe_dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::copy(file, dir.join(&name)).map_err(|e| format!("{name} n'a pas été copié : {e}"))?;
        return Ok(format!("{name} ajouté dans {}.", dir.display()));
    }
    if ext_is(&name, "luau") {
        let (_, scripts) = vise_dirs(exe_dir).ok_or("Un script .luau a besoin de VISE : ajoute d'abord l'archive de VISE.")?;
        std::fs::create_dir_all(&scripts).map_err(|e| e.to_string())?;
        std::fs::copy(file, scripts.join(&name)).map_err(|e| format!("{name} n'a pas été copié : {e}"))?;
        return Ok(format!("Script {name} ajouté dans {}.", scripts.display()));
    }
    if ["zip", "7z", "rar"].iter().any(|x| ext_is(&name, x)) {
        let tmp = std::env::temp_dir().join(format!("vta-vi-mod-{}-{}", std::process::id(), stamp_ns()));
        let result = unpack(file, &tmp).and_then(|()| add_unpacked(exe_dir, &tmp, &name));
        let _ = std::fs::remove_dir_all(&tmp);
        return result;
    }
    Err(format!("{name} : ce type de fichier n'est pas un mod (il faut un .dll, .asi, .luau, .zip, .7z ou .rar)."))
}

fn stamp_ns() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())
}

/// Unpacks `archive` into `to` with Windows' `tar.exe`.
fn unpack(archive: &Path, to: &Path) -> Result<(), String> {
    let windir = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let tar = windir.join("System32").join("tar.exe");
    if !tar.is_file() {
        return Err("tar.exe de Windows est introuvable : décompresse l'archive toi-même et ajoute le .dll ou .asi.".to_owned());
    }
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let out = std::process::Command::new(&tar)
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(to)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| format!("tar.exe n'a pas démarré : {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "L'archive n'a pas pu être décompressée ({}). Décompresse-la toi-même et ajoute le .dll ou .asi.\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// The mod unpacked in `tmp` (from the archive `archive`), installed.
fn add_unpacked(exe_dir: &Path, tmp: &Path, archive: &str) -> Result<String, String> {
    let mut files = Vec::new();
    files_under(tmp, 8, &mut files);
    // VISE itself: its folder goes beside the emulator (its proxy is loaded from there); a
    // vise.ini already there is kept.
    if let Some(core) = files.iter().find(|f| name_of(f).eq_ignore_ascii_case(VISE_CORE)) {
        let root = core.parent().unwrap_or(tmp);
        copy_into(root, exe_dir, &["vise.ini"]).map_err(|e| format!("VISE n'a pas été copié : {e}"))?;
        return Ok(format!("VISE installé à côté de l'émulateur ({}).", exe_dir.display()));
    }
    let loadable: Vec<&PathBuf> =
        files.iter().filter(|f| (ext_is(&name_of(f), "dll") || ext_is(&name_of(f), "asi")) && !runtime_file(&name_of(f))).collect();
    if let Some(root) = loadable.iter().filter_map(|f| f.parent()).min_by_key(|d| d.components().count()) {
        // The folder of the mod's files, all of it (its .ini and data beside its .asi).
        let dir = native_dir(exe_dir);
        copy_into(root, &dir, &[]).map_err(|e| format!("Le mod n'a pas été copié : {e}"))?;
        let names: Vec<String> = loadable.iter().filter(|f| f.parent() == Some(root)).map(|f| name_of(f)).collect();
        return Ok(format!("{archive} : {} ajouté dans {}.", names.join(", "), dir.display()));
    }
    let scripts: Vec<&PathBuf> = files.iter().filter(|f| ext_is(&name_of(f), "luau")).collect();
    if !scripts.is_empty() {
        let (_, dir) = vise_dirs(exe_dir).ok_or("Ces scripts .luau ont besoin de VISE : ajoute d'abord l'archive de VISE.")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for s in &scripts {
            std::fs::copy(s, dir.join(name_of(s))).map_err(|e| format!("{} n'a pas été copié : {e}", name_of(s)))?;
        }
        let names: Vec<String> = scripts.iter().map(|f| name_of(f)).collect();
        return Ok(format!("{archive} : scripts {} ajoutés dans {}.", names.join(", "), dir.display()));
    }
    Err(format!("{archive} ne contient aucun mod que le jeu charge (.dll, .asi ou .luau)."))
}

/// Sends `item`'s file to the Recycle Bin.
pub fn remove(item: &Item) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW,
    };
    use std::os::windows::ffi::OsStrExt;
    // A list of paths ending with two NULs.
    let from: Vec<u16> = item.path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    // SAFETY: the path list lives through the call.
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted != 0 {
        return Err(format!("{} n'a pas été mis à la corbeille (erreur {r}).", item.path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vta-mods-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn lists_toggles_and_adds_native_mods() {
        let exe = dir("native");
        let src = exe.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("Trainer.asi"), b"x").unwrap();
        std::fs::write(src.join("D3D12Core.dll"), b"x").unwrap();
        assert!(add(&exe, &src.join("Trainer.asi")).is_ok());
        assert!(add(&exe, &src.join("D3D12Core.dll")).is_err());
        let items = list(&exe);
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].name.as_str(), items[0].enabled, items[0].kind), ("Trainer.asi", true, Kind::Native));
        let off = set_enabled(&items[0], false).unwrap();
        assert!(off.ends_with("Trainer.asi.disabled"));
        let items = list(&exe);
        assert!(!items[0].enabled);
        assert!(set_enabled(&items[0], true).unwrap().ends_with("Trainer.asi"));
        let _ = std::fs::remove_dir_all(&exe);
    }

    #[test]
    fn an_archives_mod_folder_comes_whole() {
        let exe = dir("unpacked");
        let tmp = exe.join("tmp");
        let inner = tmp.join("CoolMod-1.0").join("CoolMod");
        std::fs::create_dir_all(inner.join("data")).unwrap();
        std::fs::write(inner.join("CoolMod.asi"), b"x").unwrap();
        std::fs::write(inner.join("CoolMod.ini"), b"x").unwrap();
        std::fs::write(inner.join("data").join("a.bin"), b"x").unwrap();
        std::fs::write(tmp.join("README.txt"), b"x").unwrap();
        let said = add_unpacked(&exe, &tmp, "CoolMod.zip").unwrap();
        assert!(said.contains("CoolMod.asi"));
        let mods = native_dir(&exe);
        assert!(mods.join("CoolMod.asi").is_file() && mods.join("CoolMod.ini").is_file() && mods.join("data").join("a.bin").is_file());
        assert!(!mods.join("README.txt").exists());
        let _ = std::fs::remove_dir_all(&exe);
    }

    #[test]
    fn vise_goes_beside_the_emulator_with_its_plugins_and_scripts() {
        let exe = dir("vise");
        let tmp = exe.join("tmp");
        let pkg = tmp.join("VISE");
        std::fs::create_dir_all(pkg.join("plugins")).unwrap();
        std::fs::create_dir_all(pkg.join("scripts")).unwrap();
        for f in ["vise_core.dll", "xinput1_4.dll", "vise.ini"] {
            std::fs::write(pkg.join(f), b"x").unwrap();
        }
        std::fs::write(pkg.join("plugins").join("vise-luau.asi"), b"x").unwrap();
        std::fs::write(pkg.join("scripts").join("hello.luau"), b"x").unwrap();
        std::fs::write(exe.join("vise.ini"), b"mine").unwrap();
        add_unpacked(&exe, &tmp, "VISE.zip").unwrap();
        assert_eq!(std::fs::read(exe.join("vise.ini")).unwrap(), b"mine");
        let items = list(&exe);
        let kinds: Vec<Kind> = items.iter().map(|i| i.kind).collect();
        assert_eq!(kinds, [Kind::Vise, Kind::VisePlugin, Kind::ViseScript]);
        let off = set_enabled(&items[0], false).unwrap();
        assert!(off.ends_with("xinput1_4.dll.off"));
        let script = items.iter().find(|i| i.kind == Kind::ViseScript).unwrap();
        assert!(set_enabled(script, false).unwrap().ends_with("hello.luau.off"));
        let _ = std::fs::remove_dir_all(&exe);
    }

    #[test]
    fn vise_ini_cannot_point_outside() {
        let exe = dir("viseini");
        std::fs::write(exe.join("vise_core.dll"), b"x").unwrap();
        std::fs::write(exe.join("vise.ini"), "[vise]\nplugins_dir = ..\\..\\Windows ; no\nscripts_dir = my scripts\n").unwrap();
        let (plugins, scripts) = vise_dirs(&exe).unwrap();
        assert_eq!(plugins, exe.join("plugins"));
        assert_eq!(scripts, exe.join("my scripts"));
        let _ = std::fs::remove_dir_all(&exe);
    }
}
