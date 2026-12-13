//! AMD frame generation: Lossless Scaling (the player's own copy, from Steam) put on the game's
//! window. VIctory-NVIDIA's FSR 3 frame generation needs DLSS, so an RTX card
//! (`streamline.rs`: "without it the title stops at the start"); on a Radeon the launcher starts
//! Lossless Scaling if it is not running, waits for the game's window and presses Lossless
//! Scaling's own shortcut there (Ctrl+Alt+S, its default), as the player would. The multiplier
//! (x2) is the one set in Lossless Scaling's profile.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const STEAM_APP: &str = "steam://rungameid/993090";

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn running() -> bool {
    Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq LosslessScaling.exe", "/NH", "/FO", "CSV"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("losslessscaling.exe"))
}

/// Steam's folder, from its own registry value.
fn steam_dir() -> Option<PathBuf> {
    let (key, value) = (w(r"Software\Valve\Steam"), w("SteamPath"));
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: a read into a buffer of the size given.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
    };
    if r != 0 {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

/// Starts Lossless Scaling if it is not running. Whether it is (or was started).
pub fn ensure_running() -> bool {
    if running() {
        return true;
    }
    if let Some(exe) = steam_dir().map(|d| d.join(r"steamapps\common\Lossless Scaling\LosslessScaling.exe"))
        && exe.is_file()
        && Command::new(&exe).spawn().is_ok()
    {
        return true;
    }
    // Another Steam library: through Steam.
    Command::new("cmd").args(["/C", "start", "", STEAM_APP]).creation_flags(CREATE_NO_WINDOW).spawn().is_ok()
}

/// Whether a window title is the game's (VIctory names it "<title> | VIctory-NVIDIA <fps> ...";
/// its console window is named after victory.exe's path, which has no " | ").
pub fn is_game_title(title: &str) -> bool {
    title.contains("| VIctory")
}

unsafe extern "system" fn each(hwnd: HWND, found: LPARAM) -> windows_sys::core::BOOL {
    let mut buf = [0u16; 256];
    // SAFETY: a top-level window handed to us, our buffer.
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    // SAFETY: as above.
    if n > 0 && unsafe { IsWindowVisible(hwnd) } != 0 && is_game_title(&String::from_utf16_lossy(&buf[..n as usize])) {
        // SAFETY: `found` is the caller's `isize`.
        unsafe { *(found as *mut isize) = hwnd as isize };
        return 0;
    }
    1
}

fn game_window() -> Option<isize> {
    let mut found: isize = 0;
    // SAFETY: the callback writes only `found`, which outlives the call.
    unsafe { EnumWindows(Some(each), &raw mut found as LPARAM) };
    (found != 0).then_some(found)
}

fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn send(keys: &[INPUT]) {
    // SAFETY: an array of keyboard inputs.
    unsafe { SendInput(keys.len() as u32, keys.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

/// The game's window brought forward and Lossless Scaling's shortcut pressed on it.
fn apply(hwnd: isize) {
    let hwnd = hwnd as HWND;
    // (A key press first: Windows lets the process that last had input bring a window forward.)
    send(&[key(VK_MENU, false), key(VK_MENU, true)]);
    // SAFETY: a window that existed a moment ago; the calls fail harmlessly if it went.
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
    std::thread::sleep(Duration::from_millis(400));
    let s = u16::from(b'S');
    send(&[key(VK_CONTROL, false), key(VK_MENU, false), key(s, false), key(s, true), key(VK_MENU, true), key(VK_CONTROL, true)]);
}

/// Waits for the game's window and puts Lossless Scaling on it; again if the window is made anew
/// (a new victory.exe restarts itself once after ~20 s). Ends once a window it was put on has
/// stood for two minutes, or after 15 minutes without one.
pub fn follow_game() {
    let began = Instant::now();
    let mut applied: Option<(isize, Instant)> = None;
    while began.elapsed() < Duration::from_secs(15 * 60) {
        std::thread::sleep(Duration::from_secs(2));
        let Some(now) = game_window() else { continue };
        match applied {
            Some((h, at)) if h == now => {
                if at.elapsed() > Duration::from_secs(120) {
                    return;
                }
            }
            _ => {
                // A few seconds for the window to settle (its swap chain made).
                std::thread::sleep(Duration::from_secs(6));
                if game_window() == Some(now) {
                    apply(now);
                    applied = Some((now, Instant::now()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn game_titles() {
        assert!(super::is_game_title("Americas | VIctory-NVIDIA 30 fps 33.3 ms/frame 1 draws/frame"));
        assert!(!super::is_game_title(r"E:\Recompiling\VIctory-NVIDIA-main\VIctory-NVIDIA-main\target\release\victory.exe"));
        assert!(!super::is_game_title("VTA VI"));
    }
}
