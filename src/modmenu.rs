//! The grp menu (Z-ROX) for larp: when the box is ticked, the launcher starts `Z-ROX.exe` by itself
//! once the player is in the world, as its guide says to do by hand (after the game is running,
//! with the character in the world, once per run).
//!
//! In the world: larp's own line `the world: the first frame of 500 draws or more` in the run's
//! `logs\play.log` (the launcher writes larp's output there), then [`SETTLE`] more, the game still
//! running. `Z-ROX.exe` is started only if its SHA-256 is the one pinned in the ini
//! (`modmenu_sha256=`, default [`PINNED_SHA256`], the grp menu V1 of 2026-12-06), checked again right
//! before it starts: another file put in its place is never run.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `Z-ROX.exe` of the grp menu V1 (2026-12-06), as its LIRE-MOI gives it.
pub const PINNED_SHA256: &str = "18f5f5cbb8ab0365d69babf54c2e34ebdfa426f156d0c592fb3a53f910d85f2a";

/// larp's line for the first frame in the world (`larp_gpu::world_frame`).
const WORLD_LINE: &str = "the world: the first frame of 500 draws or more";

/// How long after the world's first frame the menu is started: the world settles first.
const SETTLE: Duration = Duration::from_secs(15);

/// How often the log is read.
const POLL: Duration = Duration::from_secs(2);

/// How long the world is waited for at most (a first run compiles pipelines for half an hour).
const MOST: Duration = Duration::from_secs(90 * 60);

/// Where the grp menu was unpacked, beside the launcher: `downloads\grp-menu-v1\grp-menu-2026-12-06`.
pub fn default_exe(base: &Path) -> PathBuf {
    base.join("downloads").join("grp-menu-v1").join("grp-menu-2026-12-06").join("Z-ROX.exe")
}

/// Whether larp's log says the player is in the world.
pub fn in_world(log: &str) -> bool {
    log.contains(WORLD_LINE)
}

/// The SHA-256 of `file` as lower-case hex, from Windows' own `certutil`.
pub fn sha256(file: &Path) -> Option<String> {
    let out = Command::new("certutil")
        .arg("-hashfile")
        .arg(file)
        .arg("SHA256")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_certutil(&String::from_utf8_lossy(&out.stdout))
}

/// The hash line of `certutil -hashfile`'s output (its other lines are in the system's language).
pub fn parse_certutil(text: &str) -> Option<String> {
    text.lines()
        .map(|l| l.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase())
        .find(|l| l.len() == 64 && l.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// What is wrong with starting `exe`, if anything: missing, or not the pinned file.
pub fn check(exe: &Path, pinned: &str) -> Result<(), String> {
    if !exe.is_file() {
        return Err(format!("{} introuvable", exe.display()));
    }
    match sha256(exe) {
        Some(h) if h.eq_ignore_ascii_case(pinned.trim()) => Ok(()),
        Some(h) => Err(format!("{} n'est pas le fichier vérifié (SHA-256 {h}, attendu {})", exe.display(), pinned.trim())),
        None => Err(format!("empreinte de {} illisible", exe.display())),
    }
}

/// Whether the process `pid` still runs.
fn running(pid: u32) -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")))
}

/// Waits for the player to be in the world of the game `pid`, then starts `exe` once (if it is still
/// the pinned file). Returns when it was started, the game ended, or [`MOST`] passed; `say` gets
/// each step for the launcher's log.
pub fn watch(pid: u32, log: &Path, exe: &Path, pinned: &str, say: &dyn Fn(&str)) {
    let start = Instant::now();
    say(&format!("attente du monde (larp {pid}, {})", log.display()));
    loop {
        std::thread::sleep(POLL);
        if !running(pid) {
            say("le jeu s'est fermé avant le monde : menu pas lancé");
            return;
        }
        if std::fs::read(log).is_ok_and(|b| in_world(&String::from_utf8_lossy(&b))) {
            break;
        }
        if start.elapsed() > MOST {
            say("pas de monde au bout de 90 min : menu pas lancé");
            return;
        }
    }
    say("dans le monde");
    std::thread::sleep(SETTLE);
    if !running(pid) {
        say("le jeu s'est fermé : menu pas lancé");
        return;
    }
    if let Err(e) = check(exe, pinned) {
        say(&format!("menu pas lancé : {e}"));
        return;
    }
    let dir = exe.parent().unwrap_or(Path::new("."));
    match Command::new(exe).current_dir(dir).spawn() {
        Ok(c) => say(&format!("Z-ROX lancé (pid {})", c.id())),
        Err(e) => say(&format!("Z-ROX n'a pas démarré : {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_certutils_hash_line_in_any_language() {
        let fr = "Hachage SHA256 de E:\\x\\Z-ROX.exe :\r\n18f5f5cbb8ab0365d69babf54c2e34ebdfa426f156d0c592fb3a53f910d85f2a\r\nCertUtil: -hashfile La commande s'est terminée correctement.\r\n";
        assert_eq!(parse_certutil(fr).as_deref(), Some(PINNED_SHA256));
        let spaced = "SHA256 hash of x:\n18 f5 f5 cb b8 ab 03 65 d6 9b ab f5 4c 2e 34 eb df a4 26 f1 56 d0 c5 92 fb 3a 53 f9 10 d8 5f 2a\nCertUtil: done\n";
        assert_eq!(parse_certutil(spaced).as_deref(), Some(PINNED_SHA256));
        assert_eq!(parse_certutil("CertUtil: error\n"), None);
    }

    #[test]
    fn knows_the_world_from_larps_log() {
        assert!(in_world("2026-12-07T16:35:29.994996Z  INFO larp_gpu: the world: the first frame of 500 draws or more\n"));
        assert!(!in_world("INFO larp_gpu::pipeline::make: pipelines: the title's render phases are built\n"));
    }

    #[test]
    fn refuses_a_missing_or_other_file() {
        let dir = std::env::temp_dir().join(format!("vta-modmenu-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let exe = dir.join("Z-ROX.exe");
        assert!(check(&exe, PINNED_SHA256).unwrap_err().contains("introuvable"));
        std::fs::write(&exe, b"not the menu").unwrap();
        assert!(check(&exe, PINNED_SHA256).unwrap_err().contains("pas le fichier"));
        let own = sha256(&exe).unwrap();
        assert!(check(&exe, &own).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod live {
    /// The unpacked grp menu is the pinned file (run by hand: `cargo test -- --ignored grp_menu_pinned`).
    #[test]
    #[ignore]
    fn grp_menu_pinned() {
        let exe = super::default_exe(std::path::Path::new(r"E:\Recompiling"));
        assert_eq!(super::check(&exe, super::PINNED_SHA256), Ok(()));
    }
}
