//! "Fermer les applis inutiles": before the game starts, every app with a window open and the
//! background apps of a list that hold the PC's memory and the card's (browsers, other launchers,
//! music, cloud sync), except the important ones ([`PROTECTED`], [`IMPORTANT`]), are asked to close
//! the way their own close button does; what is left of them without a window afterwards is ended.
//! A process that still shows a window (a "leave the page?" question) is left alone.

use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess,
    WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
    WM_CLOSE,
};

/// Closed by default: each one's file name, lower case, and the name shown.
pub const DEFAULT: [(&str, &str); 27] = [
    ("chrome.exe", "Google Chrome"),
    ("msedge.exe", "Microsoft Edge"),
    ("firefox.exe", "Firefox"),
    ("brave.exe", "Brave"),
    ("opera.exe", "Opera / Opera GX"),
    ("vivaldi.exe", "Vivaldi"),
    ("epicgameslauncher.exe", "Epic Games Launcher"),
    ("epicwebhelper.exe", "Epic Games Launcher"),
    ("battle.net.exe", "Battle.net"),
    ("eadesktop.exe", "EA app"),
    ("origin.exe", "Origin"),
    ("upc.exe", "Ubisoft Connect"),
    ("ubisoftconnect.exe", "Ubisoft Connect"),
    ("galaxyclient.exe", "GOG Galaxy"),
    ("riotclientservices.exe", "Riot Client"),
    ("spotify.exe", "Spotify"),
    ("ms-teams.exe", "Microsoft Teams"),
    ("teams.exe", "Microsoft Teams"),
    ("whatsapp.exe", "WhatsApp"),
    ("telegram.exe", "Telegram"),
    ("slack.exe", "Slack"),
    ("onedrive.exe", "OneDrive"),
    ("wallpaper32.exe", "Wallpaper Engine"),
    ("wallpaper64.exe", "Wallpaper Engine"),
    // Seen running beside the game on 2026-12-10: Medal records all the time (its encoder on the
    // card, ~300 MB of the card's memory), and a Roblox game left open draws in the background.
    ("medal.exe", "Medal"),
    ("medalencoder.exe", "Medal"),
    ("robloxplayerbeta.exe", "Roblox"),
];

/// Never closed, even when `close=` names them: Windows' own, the game and the emulator, this
/// launcher, what the launcher itself starts (Lossless Scaling through Steam), and Claude.
const PROTECTED: [&str; 24] = [
    "vodka.exe",
    "larp.exe",
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "audiodg.exe",
    "conhost.exe",
    "victory.exe",
    "darner.exe",
    "vta-vi.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "losslessscaling.exe",
    "lossless scaling.exe",
    "claude.exe",
];

/// Never closed for having a window open (the ini's `close=` can still name them): Windows' shell
/// and security, the graphics driver's software, controller and audio tools, recording, terminals.
const IMPORTANT: [&str; 50] = [
    "applicationframehost.exe",
    "textinputhost.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "shellhost.exe",
    "lockapp.exe",
    "sihost.exe",
    "ctfmon.exe",
    "runtimebroker.exe",
    "taskhostw.exe",
    "dllhost.exe",
    "rundll32.exe",
    "securityhealthsystray.exe",
    "securityhealthservice.exe",
    "msmpeng.exe",
    "smartscreen.exe",
    "taskmgr.exe",
    "systemsettings.exe",
    "radeonsoftware.exe",
    "amdrsserv.exe",
    "amdrssrcext.exe",
    "atieclxx.exe",
    "amdow.exe",
    "cncmd.exe",
    "nvcontainer.exe",
    "nvidia app.exe",
    "nvidia share.exe",
    "ds4windows.exe",
    "dsx.exe",
    "dualsensex.exe",
    "x360ce.exe",
    "voicemeeter.exe",
    "voicemeeterpro.exe",
    "voicemeeter8.exe",
    "voicemeeter8x64.exe",
    "obs64.exe",
    "obs32.exe",
    "windowsterminal.exe",
    "openconsole.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "mintty.exe",
    "bash.exe",
    "sixm.exe",
    "sixm_launcher.exe",
    "sixm.updateagent.exe",
    "americasm.exe",
];

/// `close=a.exe;b.exe` or `keep=...` of the ini: file names, lower case, `.exe` added.
pub fn parse_names(list: Option<&str>) -> Vec<String> {
    list.unwrap_or("")
        .split([';', ','])
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .map(|s| if s.ends_with(".exe") { s } else { format!("{s}.exe") })
        .collect()
}

/// Whether a process of file name `exe` is closed: in the default list or `extra`, not in `keep`,
/// not protected, not this launcher (any "VTA VI*.exe"), and not Discord while its status is used.
pub fn wanted(exe: &str, extra: &[String], keep: &[String], keep_discord: bool) -> bool {
    let e = exe.to_ascii_lowercase();
    if PROTECTED.contains(&e.as_str()) || e.starts_with("vta vi") || keep.contains(&e) {
        return false;
    }
    if keep_discord && e.starts_with("discord") {
        return false;
    }
    DEFAULT.iter().any(|(n, _)| *n == e) || extra.contains(&e)
}

/// Whether a process of file name `exe` with a window open is closed as unused: not protected,
/// not important, not this launcher, not kept by the ini, not Discord while its status is used.
pub fn unused(exe: &str, keep: &[String], keep_discord: bool) -> bool {
    let e = exe.to_ascii_lowercase();
    !(PROTECTED.contains(&e.as_str())
        || IMPORTANT.contains(&e.as_str())
        || e.starts_with("vta vi")
        || keep.contains(&e)
        || (keep_discord && e.starts_with("discord")))
}

/// The processes with a visible top-level window that has a title (the apps open on the desktop).
fn with_open_window() -> Vec<u32> {
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: `lparam` is the Vec below, alive for the whole `EnumWindows` call.
        unsafe {
            let out = &mut *(lparam as *mut Vec<u32>);
            if IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() && GetWindowTextLengthW(hwnd) > 0 {
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid != 0 && !out.contains(&pid) {
                    out.push(pid);
                }
            }
        }
        1
    }
    let mut out: Vec<u32> = Vec::new();
    // SAFETY: the callback only reads windows and writes into `out`, which outlives the call.
    unsafe { EnumWindows(Some(each), &mut out as *mut Vec<u32> as LPARAM) };
    out
}

/// The name shown for `exe`.
pub fn shown(exe: &str) -> String {
    let e = exe.to_ascii_lowercase();
    DEFAULT
        .iter()
        .find(|(n, _)| *n == e)
        .map_or_else(|| exe.trim_end_matches(".exe").trim_end_matches(".EXE").to_owned(), |(_, s)| (*s).to_owned())
}

/// A running process the list names.
#[derive(Clone, Debug)]
pub struct Found {
    pub pid: u32,
    pub exe: String,
    /// Its working set, bytes (0 when it could not be asked).
    pub ram: u64,
}

/// Per app shown, its processes' memory summed, largest first: ("Google Chrome", bytes, count).
pub fn summary(found: &[Found]) -> Vec<(String, u64, usize)> {
    let mut out: Vec<(String, u64, usize)> = Vec::new();
    for f in found {
        let name = shown(&f.exe);
        match out.iter_mut().find(|(n, ..)| *n == name) {
            Some(e) => {
                e.1 += f.ram;
                e.2 += 1;
            }
            None => out.push((name, f.ram, 1)),
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle we opened and own.
        unsafe { CloseHandle(self.0) };
    }
}

fn open(pid: u32, access: u32) -> Option<Handle> {
    // SAFETY: plain call; a null handle is checked.
    let h = unsafe { OpenProcess(access, 0, pid) };
    (!h.is_null()).then_some(Handle(h))
}

/// A running process to wait on (the game the launcher started).
pub struct Process(Handle);

// SAFETY: a process handle may be waited on and closed from any thread; only the owner closes it.
unsafe impl Send for Process {}

impl Process {
    pub fn open(pid: u32) -> Option<Self> {
        open(pid, PROCESS_SYNCHRONIZE).map(Process)
    }

    /// Waits up to `ms` for it to end; whether it still runs.
    pub fn runs_after(&self, ms: u32) -> bool {
        // SAFETY: a process handle opened with SYNCHRONIZE.
        unsafe { WaitForSingleObject(self.0.0, ms) != WAIT_OBJECT_0 }
    }
}

fn ram_of(pid: u32) -> u64 {
    let Some(h) = open(pid, PROCESS_QUERY_LIMITED_INFORMATION) else { return 0 };
    // SAFETY: the counters are written into a local of the size given.
    unsafe {
        let mut c: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(h.0, &mut c, c.cb) != 0 { c.WorkingSetSize as u64 } else { 0 }
    }
}

/// Every running process `wanted` names, and every one with a window open that is [`unused`]
/// (not this one, nor the process that started it).
pub fn find(extra: &[String], keep: &[String], keep_discord: bool) -> Vec<Found> {
    let me = std::process::id();
    let windowed = with_open_window();
    // (pid, parent, file name) of every process.
    let mut all: Vec<(u32, u32, String)> = Vec::new();
    // SAFETY: a snapshot walked with an entry of the right size, closed by `Handle`.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return Vec::new();
        }
        let snap = Handle(snap);
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap.0, &mut e) != 0;
        while more {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            all.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
            more = Process32NextW(snap.0, &mut e) != 0;
        }
    }
    let parent = all.iter().find(|(pid, ..)| *pid == me).map_or(0, |(_, parent, _)| *parent);
    all.into_iter()
        .filter(|(pid, _, exe)| {
            *pid != me
                && *pid != 0
                && *pid != parent
                && (wanted(exe, extra, keep, keep_discord) || (windowed.contains(pid) && unused(exe, keep, keep_discord)))
        })
        .map(|(pid, _, exe)| Found { pid, exe, ram: ram_of(pid) })
        .collect()
}

/// The visible top-level windows (not owned by another) of the processes `pids`.
fn windows_of(pids: &[u32]) -> Vec<HWND> {
    struct Ask<'a> {
        pids: &'a [u32],
        out: Vec<HWND>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: `lparam` is the `Ask` below, alive for the whole `EnumWindows` call.
        unsafe {
            let ask = &mut *(lparam as *mut Ask);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if ask.pids.contains(&pid) && IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() {
                ask.out.push(hwnd);
            }
        }
        1
    }
    let mut ask = Ask { pids, out: Vec::new() };
    // SAFETY: the callback only reads windows and writes into `ask`, which outlives the call.
    unsafe { EnumWindows(Some(each), &mut ask as *mut Ask as LPARAM) };
    ask.out
}

/// What [`close`] did: processes gone, ended after their windows closed, and left running (a
/// window still open, or no right to end them).
#[derive(Default, Debug)]
pub struct Closed {
    pub gone: usize,
    pub ended: usize,
    pub left: Vec<String>,
}

/// Asks every window of `found` to close, waits up to `wait` for the processes to end, then ends
/// those that are left without a visible window (background helpers, tray apps).
pub fn close(found: &[Found], wait: Duration) -> Closed {
    let pids: Vec<u32> = found.iter().map(|f| f.pid).collect();
    let handles: Vec<(usize, Option<Handle>)> = found
        .iter()
        .enumerate()
        .map(|(i, f)| (i, open(f.pid, PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION)))
        .collect();
    for hwnd in windows_of(&pids) {
        // SAFETY: a message to another process's window; nothing of ours is passed.
        unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
    }
    let exited = |h: &Handle| {
        // SAFETY: a process handle opened with SYNCHRONIZE.
        unsafe { WaitForSingleObject(h.0, 0) == WAIT_OBJECT_0 }
    };
    let start = Instant::now();
    while start.elapsed() < wait && handles.iter().any(|(_, h)| h.as_ref().is_some_and(|h| !exited(h))) {
        std::thread::sleep(Duration::from_millis(200));
    }
    let mut result = Closed::default();
    let alive: Vec<u32> = handles.iter().filter(|(_, h)| h.as_ref().is_some_and(|h| !exited(h))).map(|(i, _)| found[*i].pid).collect();
    let with_window: Vec<u32> = windows_of(&alive)
        .iter()
        .map(|&hwnd| {
            let mut pid = 0u32;
            // SAFETY: plain query.
            unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
            pid
        })
        .collect();
    for (i, h) in &handles {
        let f = &found[*i];
        match h {
            None => result.left.push(shown(&f.exe)),
            Some(h) if exited(h) => result.gone += 1,
            Some(_) if with_window.contains(&f.pid) => result.left.push(shown(&f.exe)),
            Some(h) => {
                // SAFETY: a handle opened with PROCESS_TERMINATE.
                if unsafe { TerminateProcess(h.0, 0) } != 0 {
                    result.ended += 1;
                } else {
                    result.left.push(shown(&f.exe));
                }
            }
        }
    }
    result.left.sort();
    result.left.dedup();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_ini() {
        assert_eq!(parse_names(Some(" Discord ; obs64.exe,,X.EXE ")), ["discord.exe", "obs64.exe", "x.exe"]);
        assert!(parse_names(None).is_empty());
    }

    #[test]
    fn what_is_closed() {
        let none: Vec<String> = Vec::new();
        assert!(wanted("chrome.exe", &none, &none, true));
        assert!(wanted("MSEdge.EXE", &none, &none, true));
        assert!(!wanted("notepad.exe", &none, &none, true));
        // Added and kept by the ini.
        assert!(wanted("obs64.exe", &parse_names(Some("obs64")), &none, true));
        assert!(!wanted("chrome.exe", &none, &parse_names(Some("chrome")), true));
        // Never: Windows, the emulator, this launcher, Steam (Lossless Scaling), Claude.
        for p in ["explorer.exe", "svchost.exe", "victory.exe", "VTA VI.exe", "VTA VI TEST.exe", "steam.exe", "claude.exe"] {
            assert!(!wanted(p, &parse_names(Some(p)), &none, true), "{p}");
        }
        // Discord: kept while its status is shown, closable otherwise when the ini names it.
        let discord = parse_names(Some("discord"));
        assert!(!wanted("Discord.exe", &discord, &none, true));
        assert!(wanted("Discord.exe", &discord, &none, false));
        assert!(!wanted("Discord.exe", &none, &none, false));
    }


    #[test]
    fn what_is_closed_for_having_a_window() {
        let none: Vec<String> = Vec::new();
        // Any app open on the desktop.
        for p in ["notepad.exe", "Code.exe", "vm-app.exe", "Photos.exe"] {
            assert!(unused(p, &none, true), "{p}");
        }
        // Never: Windows, the emulators, this launcher, Claude, the driver's software, controller
        // tools, recording, terminals; the ini's keep=; Discord while its status is shown.
        for p in ["explorer.exe", "vodka.exe", "larp.exe", "VTA VI skuza.exe", "claude.exe", "RadeonSoftware.exe", "DSX.exe", "obs64.exe", "WindowsTerminal.exe", "steam.exe"] {
            assert!(!unused(p, &none, true), "{p}");
        }
        assert!(!unused("notepad.exe", &parse_names(Some("notepad")), true));
        assert!(!unused("Discord.exe", &none, true));
        assert!(unused("Discord.exe", &none, false));
    }

    /// What JOUER would offer to close on this PC now (closes nothing): `cargo test -- --ignored lists`.
    #[test]
    #[ignore]
    fn lists_what_would_be_closed_here() {
        for (name, ram, n) in summary(&find(&[], &[], true)) {
            println!("would close: {name} ({} MB, {n} process(es))", ram >> 20);
        }
    }
    #[test]
    fn summary_per_app() {
        let f = |pid, exe: &str, ram| Found { pid, exe: exe.into(), ram };
        let s = summary(&[f(1, "chrome.exe", 300), f(2, "chrome.exe", 500), f(3, "spotify.exe", 900), f(4, "foo.exe", 0)]);
        assert_eq!(s, [("Spotify".to_owned(), 900, 1), ("Google Chrome".to_owned(), 800, 2), ("foo".to_owned(), 0, 1)]);
    }
}
