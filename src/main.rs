//! VTA VI: picks the console profile and the PC's tier, then starts `victory.exe play`
//! (VIctory-NVIDIA) on the dump in a console window of its own.
#![windows_subsystem = "windows"]

mod americasm;
mod apps;
mod discord;
mod gamesettings;
mod logo;
mod modmenu;
mod mods;
mod online;
mod skin;
mod theme;
mod lsfg;
mod pads;
mod profiles;
mod playtime;
mod saves;

use profiles::{Choice, Console, FrameGen, Hardware, Tier};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_F4, VK_F8, VK_F11};

const ID_SERIES_X: i32 = 101;
const ID_SERIES_S: i32 = 102;
const ID_LOW: i32 = 111;
const ID_MID: i32 = 112;
const ID_HIGH: i32 = 113;
const ID_PRELOAD: i32 = 121;
const ID_COMPAT: i32 = 122;
const ID_DIAG: i32 = 123;
const ID_ZEN3: i32 = 124;
const ID_CLOSEAPPS: i32 = 125;
const ID_FSR4_HISTORY: i32 = 120;
const ID_LOWGFX: i32 = 126;
const ID_NATIVE: i32 = 127;
const ID_DISCORD: i32 = 128;
const ID_RUMBLE: i32 = 129;
const ID_FG_OFF: i32 = 151;
const ID_FG_AMD: i32 = 152;
const ID_FG_NVIDIA: i32 = 153;
const ID_FG_FSR: i32 = 154;
const ID_FG_FSR_LS: i32 = 155;
// FSR 3's multiplier: X2 is FidelityFX's own, X3 to X6 VIctory's frame generation (`VICTORY_WARP_X`).
const ID_FGX_2: i32 = 156;
const ID_FGX_3: i32 = 157;
const ID_FGX_4: i32 = 158;
const ID_FGX_6: i32 = 159;
const ID_PLAY: i32 = 131;
const ID_QUIT: i32 = 132;
const ID_ONLINE: i32 = 190;
const ID_SERVERS: i32 = 193;
const ID_SAVE_LIST: i32 = 141;
const ID_SAVE_ADD: i32 = 142;
const ID_SAVE_USE: i32 = 143;
const ID_SAVE_OPEN: i32 = 144;
const ID_SAVE_CURRENT: i32 = 145;
const ID_SAVE_NEW: i32 = 146;
const ID_PROGRESS_LIST: i32 = 147;
const ID_FUN_LABEL: i32 = 148;
const ID_PROGRESS_LABEL: i32 = 149;
const ID_PAD: i32 = 161;
const ID_MODMENU: i32 = 162;
// Ray tracing (`rt=0` in the ini: `LARP_RT=off`).
const ID_RT: i32 = 189;
// The Mods window (`mods`): its button on the main window, then its own controls.
const ID_MODS: i32 = 163;
const ID_LANG: i32 = 188;
const ID_FPS: i32 = 191;
const ID_PAD_VOLUME: i32 = 192;
const ID_M_INFO: i32 = 181;
const ID_M_LIST: i32 = 182;
const ID_M_ADD: i32 = 183;
const ID_M_TOGGLE: i32 = 184;
const ID_M_REMOVE: i32 = 185;
const ID_M_OPEN: i32 = 186;
const ID_M_CLOSE: i32 = 187;
// The servers window (`americasm`): its controls (its button on the main window is ID_SERVERS).
const ID_V_INFO: i32 = 201;
const ID_V_SEARCH: i32 = 202;
const ID_V_LIST: i32 = 203;
const ID_V_ABOUT: i32 = 204;
const ID_V_JOIN: i32 = 205;
const ID_V_REFRESH: i32 = 206;
const ID_V_GET: i32 = 207;
const ID_V_CLOSE: i32 = 208;
// The look (`theme`): light or dark.
const ID_THEME_LIGHT: i32 = 164;
const ID_THEME_DARK: i32 = 165;
const ID_THEME_LABEL: i32 = 166;
const ID_GRP_OPTIONS: i32 = 167;
const ID_FULLSCREEN: i32 = 133;
// Labels and boxes, named so the layout can move them.
const ID_TITLE: i32 = 171;
const ID_PC: i32 = 172;
const ID_LOGO: i32 = 173;
const ID_GRP_CONSOLE: i32 = 174;
const ID_GRP_TIER: i32 = 175;
const ID_GRP_FG: i32 = 176;
const ID_FGX_LABEL: i32 = 177;
const ID_GRP_SAVES: i32 = 178;
/// The timer that looks at the pads again (`pads`).
const PAD_TIMER: usize = 1;

/// The fun saves shown in their list, in its order.
static SAVE_ENTRIES: Mutex<Vec<saves::Entry>> = Mutex::new(Vec::new());
/// The real-progress saves shown in their list, in its order.
static PROGRESS_ENTRIES: Mutex<Vec<saves::Entry>> = Mutex::new(Vec::new());
/// While in full screen: the window's style and placement before it.
static FULL: Mutex<Option<(isize, WINDOWPLACEMENT)>> = Mutex::new(None);

// (Win32_UI_Controls in windows-sys; the two values are fixed by Win32.)
const SS_LEFT: u32 = 0;
const SS_BITMAP: u32 = 0x0E;
const SS_NOPREFIX: u32 = 0x80;

/// The launcher's name: its file's ("VTA VI", or "VTA VI test" for the copy that runs the test
/// build), which names its settings file, its window and its Discord log.
fn app_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .filter(|s| is_launcher_name(s))
        .unwrap_or_else(|| "VTA VI".to_owned())
}

fn is_launcher_name(stem: &str) -> bool {
    stem.starts_with("VTA VI") || stem == "VTA more better"
}

fn ini_name() -> String {
    format!("{}.ini", app_name())
}
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The play time counted so far ([`playtime`]), beside the launcher.
fn playtime_file() -> PathBuf {
    base_dir().join(format!("{} temps de jeu.txt", playtime_name(&app_name())))
}

/// Whose play time a launcher shows and adds to: "VTA more better" plays skuza's saves, so its
/// hours are skuza's too.
fn playtime_name(app: &str) -> &str {
    if app == "VTA more better" { "VTA VI skuza" } else { app }
}

/// Where the launcher lives; the default paths are beside it.
fn base_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

/// `key=value` lines of `VTA VI.ini`.
fn read_ini() -> Vec<(String, String)> {
    std::fs::read_to_string(base_dir().join(ini_name()))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

fn ini_get<'a>(ini: &'a [(String, String)], key: &str) -> Option<&'a str> {
    ini.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

struct Paths {
    /// The VIctory-NVIDIA repository (its `victory.toml` is read from there).
    repo: PathBuf,
    game: PathBuf,
}

fn paths(ini: &[(String, String)]) -> Paths {
    let base = base_dir();
    Paths {
        repo: ini_get(ini, "repo")
            .map(PathBuf::from)
            .unwrap_or_else(|| base.join("VIctory-NVIDIA-main").join("VIctory-NVIDIA-main")),
        game: ini_get(ini, "game")
            .map(PathBuf::from)
            .unwrap_or_else(|| base.join("lolololo").join("game_scarlett_master.exe")),
    }
}

/// A Darner repository (the renamed successor: `darner.exe`, `DARNER_...` names) rather than VIctory.
fn is_darner(repo: &Path) -> bool {
    repo.join("apps").join("darner").join("Cargo.toml").is_file()
}

/// A larp repository (gamingwithhomie's fork: `larp.exe run`, `LARP_...` names in its environment),
/// or one of its release packages (the `Larp` folder of `larp-<version>-windows-...-FULL.zip`), or a
/// VODKA package ([`vodka_package`]).
fn is_larp(repo: &Path) -> bool {
    repo.join("apps").join("larp").join("Cargo.toml").is_file() || larp_package(repo) || vodka_package(repo)
}

/// A larp release package: `bin\larp.exe` with its `fsr`, `dlss`, `D3D12` and `shader-replace`
/// beside it, built by its authors (no hold-to-skip of the intro).
fn larp_package(repo: &Path) -> bool {
    repo.join("bin").join("larp.exe").is_file() && !repo.join("apps").join("larp").join("Cargo.toml").is_file()
}

/// A VODKA package, as VTA VI's setup installs it: `bin\vodka.exe` with `D3D12`, `fsr` and
/// `shader-replace` beside it, and `BUILD.txt` (`mvfg=6` where larp's MVFG was ported in).
fn vodka_package(repo: &Path) -> bool {
    repo.join("bin").join("vodka.exe").is_file() && !repo.join("apps").join("larp").join("Cargo.toml").is_file()
}

/// A package (larp's or VODKA's): its program in `bin\`, its own shader cache in `cache\`.
fn is_package(repo: &Path) -> bool {
    larp_package(repo) || vodka_package(repo)
}

/// The most frames to one of the title's larp's MVFG makes there (its F10 menu's last choice): 6x in
/// a source tree we build and in packages from v1.1.11 (its `mvfg.rs` `MOST` 5); 4x in older
/// packages and one whose `BUILD.txt` names no version.
/// VODKA (skuza's fork of larp) has no MVFG of its own: FSR's 2x only, unless larp's was ported into
/// the tree (`crates\larp-gpu\src\mvfg.rs`, or `mvfg=6` in a package's `BUILD.txt`: 6x).
fn larp_mvfg_most(repo: &Path) -> u32 {
    if is_vodka(repo) {
        let ported = repo.join("crates").join("larp-gpu").join("src").join("mvfg.rs").is_file()
            || std::fs::read_to_string(repo.join("BUILD.txt")).is_ok_and(|t| t.lines().any(|l| l.trim() == "mvfg=6"));
        return if ported { 6 } else { 2 };
    }
    if !larp_package(repo) {
        return 6;
    }
    let build = std::fs::read_to_string(repo.join("BUILD.txt")).unwrap_or_default();
    match profiles::larp_version(&build) {
        Some(v) if v >= (1, 1, 11) => 6,
        _ => 4,
    }
}

/// A VODKA source tree (skuza's fork of larp): larp's layout and `LARP_...` names, its program
/// `vodka.exe` (the `[[bin]]` of `apps\larp\Cargo.toml`).
fn is_vodka(repo: &Path) -> bool {
    vodka_package(repo)
        || std::fs::read_to_string(repo.join("apps").join("larp").join("Cargo.toml")).is_ok_and(|t| t.contains("name = \"vodka\""))
}

/// A larp-more-better source tree (a fork of larp, `larp.exe`): it alone has larp's settings registry
/// as a crate of its own.
fn is_more_better(repo: &Path) -> bool {
    repo.join("apps").join("larp").join("Cargo.toml").is_file()
        && repo.join("crates").join("larp-settings-core").join("Cargo.toml").is_file()
}

/// larp-more-better's data folder, beside the shared one: its settings are its own (its guide says
/// not to give it another build's `settings.ini`), the title's `saves` and `storage` are the shared
/// ones, through junctions. An error rather than a game started without the user's saves.
fn more_better_data(shared: &Path) -> Result<PathBuf, String> {
    let own = shared.with_file_name("data-more-better");
    let title = own.join("7952987A");
    std::fs::create_dir_all(&title).map_err(|e| format!("{} : {e}", title.display()))?;
    for part in ["saves", "storage"] {
        let (link, target) = (title.join(part), shared.join("7952987A").join(part));
        std::fs::create_dir_all(&target).map_err(|e| format!("{} : {e}", target.display()))?;
        let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
        if same(&link, &target) {
            continue;
        }
        // An empty folder or a dead junction goes; a folder with files in it stays, and is an error.
        let _ = std::fs::remove_dir(&link);
        let made = std::process::Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if !same(&link, &target) {
            let why = made.map_or_else(|e| e.to_string(), |o| String::from_utf8_lossy(&o.stderr).trim().to_owned());
            return Err(format!("{} ne mène pas à {} ({why})", link.display(), target.display()));
        }
    }
    Ok(own)
}

fn emulator_exe(repo: &Path) -> &'static str {
    if is_vodka(repo) {
        "vodka.exe"
    } else if is_larp(repo) {
        "larp.exe"
    } else if is_darner(repo) {
        "darner.exe"
    } else {
        "victory.exe"
    }
}

/// larp's own folders, `%LOCALAPPDATA%\larp-vta-test\{cache,data}` (`LARP_CACHE_DIR`,
/// `LARP_DATA_DIR`): apart from its default `%LOCALAPPDATA%\larp`. Seeded once with VIctory's
/// saves (both `saves` and `storage`, as its guide says).
fn larp_dirs() -> Option<(PathBuf, PathBuf)> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let home = local.join("larp-vta-test");
    let (cache, data) = (home.join("cache"), home.join("data"));
    let title = data.join("7952987A");
    if !title.exists() {
        let from = local.join("victory").join("data").join("7952987A");
        for part in ["saves", "storage"] {
            let src = from.join(part);
            if src.is_dir() {
                let _ = copy_tree(&src, &title.join(part));
            }
        }
    }
    let _ = std::fs::create_dir_all(&cache);
    let _ = std::fs::create_dir_all(&data);
    Some((cache, data))
}

/// The environment larp runs with: the launcher's choice, its folders, AMD's FSR files and the
/// replacement shaders its build compiled, then the ini's `extra=` (they win).
/// A package keeps its own shader cache (`cache\` in its folder, as its `launch.ps1` does: another
/// build's pipelines are not its); the saves in `data` are shared.
fn larp_env(c: &Choice, p: &Paths) -> Vec<(String, String)> {
    let mut env = profiles::larp_env(c, larp_mvfg_most(&p.repo));
    // Pipelines made faster while the title waits at its menu for them: more compiles at once on
    // a PC where larp takes few (`profiles::larp_pipeline_threads`), at normal priority while it
    // waits (larp's default is below normal throughout). `extra=` wins over both.
    if let Some(n) = HW.get().and_then(|h| profiles::larp_pipeline_threads(h.threads, h.ram_mb)) {
        env.push(("LARP_PRELOAD_THREADS".into(), n.to_string()));
    }
    // skuza makes its pipelines again after an update that changes its translation (0.8: ~88k at
    // ~5 s of the driver each on an RX 6650 XT, hours before the menu). Lazy: only the drawn ones
    // before the title, the rest when first needed (from the cache once made); and more compiles at
    // once while it plays (its cap is 2 on 12 threads), at its below-normal priority. 0.8.1, 19/12:
    // to the profile screen in ~5 min.
    if is_vodka(&p.repo) {
        env.push(("LARP_LAZY_PIPELINES".into(), "1".into()));
        if let Some(n) = HW.get().map(|h| profiles::vodka_pipeline_threads(h.threads)) {
            env.push(("LARP_PRELOAD_THREADS".into(), n.to_string()));
            env.push(("LARP_IN_WORLD_PIPELINE_WORKERS".into(), n.to_string()));
        }
    }
    // larp-more-better's way to the same: only compute and drawn pipelines made before the title.
    if is_more_better(&p.repo) {
        env.push(("LARP_PREWARM_TIER".into(), "essential".into()));
        if let Some(n) = HW.get().map(|h| profiles::vodka_pipeline_threads(h.threads)) {
            env.push(("LARP_PRELOAD_THREADS".into(), n.to_string()));
        }
    }
    // Ray tracing off (`rt=0`, the Options box): rays against an empty structure. On skuza 0.8.1
    // its pool grew to 1.5 GB in the city on an 8 GB card (8 fps, 19/12). `extra=` still wins.
    if ini_get(&read_ini(), "rt") == Some("0") {
        env.push(("LARP_RT".into(), "off".into()));
    }
    // The cap on the title's own frames (`fps=`, the Limite fps button); 1000 is none in practice.
    if let Some(fps) = fps_cap(ini_get(&read_ini(), "fps")) {
        env.push(("LARP_FRAME_RATE".into(), fps.to_string()));
    }
    // The controller. `LARP_RUMBLE` is our own switch in skuza and larp-more-better; larp does not
    // know it, and would count it into its pipeline cache's key.
    if is_vodka(&p.repo) || is_more_better(&p.repo) {
        env.extend(pad_env(ini_get(&read_ini(), "rumble") != Some("0"), pad_volume(ini_get(&read_ini(), "padvol"))));
    }
    env.push(("LARP_PIPELINE_HOLD_PRIORITY".into(), "normal".into()));
    // Device-removed data (DRED): a GPU crash (0x887A0006, 2026-12-07) then names the command the
    // card stopped at, the faulting address and the title's program, in `logs\play.log`.
    env.push(("LARP_D3D12_DRED".into(), "1".into()));
    // The performance panel (F9) from the start: the title's fps, frame generation's in brackets,
    // the card's memory. `perf=0` in the ini leaves it hidden until F9.
    if ini_get(&read_ini(), "perf") != Some("0") {
        env.push(("LARP_PERF_OVERLAY".into(), "1".into()));
    }
    if let Some(game_dir) = p.game.parent() {
        env.push(("LARP_GAME_DIR".into(), game_dir.display().to_string()));
    }
    if let Some((cache, data)) = larp_dirs() {
        // VODKA's pipelines are not larp's either: its own cache beside larp's; the saves are shared.
        let cache = if is_package(&p.repo) {
            p.repo.join("cache")
        } else if is_vodka(&p.repo) {
            cache.with_file_name("cache-vodka")
        } else if is_more_better(&p.repo) {
            cache.with_file_name("cache-more-better")
        } else {
            cache
        };
        // Made by `play` before the start, which stops there when it cannot be.
        let data = if is_more_better(&p.repo) { data.with_file_name("data-more-better") } else { data };
        let _ = std::fs::create_dir_all(&cache);
        env.push(("LARP_CACHE_DIR".into(), cache.display().to_string()));
        env.push(("LARP_DATA_DIR".into(), data.display().to_string()));
    }
    let bin = p.repo.join("bin");
    let fsr = [bin.join("fsr"), p.repo.join("fsr"), p.repo.join("amd-sdk").join("FidelityFX").join("bin")]
        .into_iter()
        .find(|d| d.join("amd_fidelityfx_loader_dx12.dll").is_file());
    if let Some(dir) = fsr {
        env.push(("LARP_FSR_PATH".into(), dir.display().to_string()));
    }
    if bin.join("dlss").join("nvngx_dlss.dll").is_file() {
        env.push(("LARP_DLSS_PATH".into(), bin.join("dlss").display().to_string()));
    }
    let shaders = [bin.join("shader-replace"), p.repo.join("target").join("shader-replace")].into_iter().find(|d| d.is_dir());
    if let Some(shaders) = shaders {
        env.push(("LARP_SHADER_REPLACE".into(), shaders.display().to_string()));
    }
    // VODKA: the mods of the Mods window for any of its builds (release, zen3, diag), not only the
    // one whose folder holds them.
    if is_vodka(&p.repo)
        && let Some(dir) = emulator_dir(&p.repo)
    {
        env.push(("LARP_MODS_DIR".into(), mods::native_dir(&dir).display().to_string()));
    }
    for s in ini_get(&read_ini(), "extra").unwrap_or("").split(';').map(str::trim) {
        if let Some((k, v)) = s.split_once('=') {
            env.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    env
}

/// The ini's `home=`: the folder of a VIctory build kept apart from the others ("VTA VI old", for
/// comparing). Its saves are never the ones skuza and larp play, nor copied into theirs.
fn ini_home(ini: &[(String, String)]) -> Option<PathBuf> {
    ini_get(ini, "home").map(str::trim).filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// For a Darner repository: its own home, `%LOCALAPPDATA%\darner-vta-test`, so Darner never moves
/// `%LOCALAPPDATA%\victory` (its first start without `DARNER_HOME` renames that folder, which the
/// VIctory build still uses). Seeded once with VIctory's saves and F1 settings. Before any thread.
fn darner_home(repo: &Path) {
    // `home=`: a build kept apart, with its own saves, settings and progress ([`share_dir`]).
    if let Some(home) = ini_home(&read_ini()) {
        // SAFETY: called first in `main`, before any other thread exists.
        unsafe { std::env::set_var("VICTORY_HOME", home) };
        return;
    }
    if !is_darner(repo) || std::env::var_os("VICTORY_HOME").is_some() || std::env::var_os("DARNER_HOME").is_some() {
        return;
    }
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else { return };
    let home = local.join("darner-vta-test");
    let title = home.join("data").join("7952987A");
    if !title.exists() {
        let from = local.join("victory").join("data").join("7952987A");
        for part in ["saves", "storage"] {
            let src = from.join(part);
            if src.is_dir() {
                let _ = copy_tree(&src, &title.join(part));
            }
        }
    }
    let settings = local.join("victory").join("victory-settings.txt");
    if !home.join("victory-settings.txt").exists() && !home.join("darner-settings.txt").exists() && settings.is_file() {
        let _ = std::fs::create_dir_all(&home);
        let _ = std::fs::copy(&settings, home.join("victory-settings.txt"));
    }
    let _ = std::fs::create_dir_all(&home);
    // SAFETY: called first in `main`, before any other thread exists.
    unsafe {
        std::env::set_var("VICTORY_HOME", &home);
        std::env::set_var("DARNER_HOME", &home);
    }
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn save_ini(c: &Choice, zen3: bool, lowgfx: bool, native: bool, discord_on: bool, rumble: bool, closeapps: bool, fsr4full: bool, modmenu: bool, rt: bool, p: &Paths) {
    let text = format!(
        "console={}\r\ntier={}\r\npreload={}\r\ncompat={}\r\ndiag={}\r\nframegen={}\r\nzen3={}\r\nlowgfx={}\r\nnative={}\r\nrepo={}\r\ngame={}\r\n",
        if c.console == Console::SeriesS { "s" } else { "x" },
        match c.tier {
            Tier::Low => "low",
            Tier::Mid => "mid",
            Tier::High => "high",
        },
        u8::from(c.preload),
        u8::from(c.compat),
        u8::from(c.diag),
        match c.framegen {
            FrameGen::Off => "off",
            FrameGen::Amd => "amd",
            FrameGen::AmdFsr => "fsr",
            FrameGen::AmdFsrLs => "fsrls",
            FrameGen::Nvidia => "nvidia",
        },
        u8::from(zen3),
        u8::from(lowgfx),
        u8::from(native),
        p.repo.display(),
        p.game.display()
    );
    // Keys the window has no control for, kept as the user wrote them.
    let mut text = text;
    let ini = read_ini();
    for key in ["discord", "fps", "padvol", "perf", "home", "modmenu_exe", "modmenu_sha256", "nofreeze", "extra", "close", "keep", "window", "stream", "theme", "logo", "sonic", "lang"] {
        if let Some(v) = ini_get(&ini, key) {
            text.push_str(&format!("{key}={v}\r\n"));
        }
    }
    text.push_str(&format!("discordstatus={}\r\n", u8::from(discord_on)));
    text.push_str(&format!("rumble={}\r\n", u8::from(rumble)));
    text.push_str(&format!("closeapps={}\r\n", u8::from(closeapps)));
    text.push_str(&format!("fsr4full={}\r\n", u8::from(fsr4full)));
    text.push_str(&format!("modmenu={}\r\n", u8::from(modmenu)));
    text.push_str(&format!("rt={}\r\n", u8::from(rt)));
    text.push_str(&format!("fgx={}\r\n", c.fgx));
    let _ = std::fs::write(base_dir().join(ini_name()), text);
}

/// Sets one `key=value` line of the ini, the others kept as they are.
fn set_ini_key(key: &str, value: &str) {
    let file = base_dir().join(ini_name());
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    let mut text: String = old
        .lines()
        .filter(|l| l.split_once('=').is_none_or(|(k, _)| k.trim() != key))
        .map(|l| format!("{l}\r\n"))
        .collect();
    text.push_str(&format!("{key}={value}\r\n"));
    let _ = std::fs::write(file, text);
}

// ---------------------------------------------------------------- hardware

fn reg_bytes(subkey: &str, value: &str) -> Option<Vec<u8>> {
    let (sk, v) = (w(subkey), w(value));
    let mut len = 0u32;
    // SAFETY: size query, then a read into a buffer of that size.
    unsafe {
        if RegGetValueW(HKEY_LOCAL_MACHINE, sk.as_ptr(), v.as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), std::ptr::null_mut(), &mut len)
            != ERROR_SUCCESS
            || len == 0
        {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        if RegGetValueW(HKEY_LOCAL_MACHINE, sk.as_ptr(), v.as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
            != ERROR_SUCCESS
        {
            return None;
        }
        buf.truncate(len as usize);
        Some(buf)
    }
}

/// The display adapter with the most memory of its own, from the drivers' registry entries
/// (the same source the 7900XTX fork's launcher reads).
fn gpu() -> (String, u64) {
    const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut best = (String::from("carte inconnue"), 0u64);
    for i in 0..16 {
        let key = format!(r"{CLASS}\{i:04}");
        let bytes = reg_bytes(&key, "HardwareInformation.qwMemorySize")
            .or_else(|| reg_bytes(&key, "HardwareInformation.MemorySize"));
        let size = match bytes.as_deref() {
            Some(b) if b.len() >= 8 => u64::from_le_bytes(b[..8].try_into().unwrap_or_default()),
            Some(b) if b.len() >= 4 => u64::from(u32::from_le_bytes(b[..4].try_into().unwrap_or_default())),
            _ => continue,
        };
        if size > best.1 {
            let name = reg_bytes(&key, "DriverDesc")
                .map(|b| {
                    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                    String::from_utf16_lossy(&u).trim_end_matches('\0').to_owned()
                })
                .unwrap_or_else(|| "carte graphique".into());
            best = (name, size);
        }
    }
    best
}

fn hardware() -> Hardware {
    let (gpu, vram) = gpu();
    // SAFETY: plain query with the size field set.
    let ram = unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) != 0 { m.ullTotalPhys } else { 0 }
    };
    Hardware {
        gpu,
        vram_mb: vram >> 20,
        ram_mb: ram >> 20,
        threads: std::thread::available_parallelism().map_or(0, |n| n.get()),
        cpu_zen3: cpu_runs_znver3(),
    }
}

/// The CPU's vendor and family (CPUID leaves 0 and 1), for [`profiles::runs_znver3`].
fn cpu_runs_znver3() -> bool {
    use std::arch::x86_64::__cpuid;
    // (CPUID is on every x86-64 CPU; safe to call in this toolchain.)
    let (v, f) = (__cpuid(0), __cpuid(1));
    let vendor: Vec<u8> = [v.ebx, v.edx, v.ecx].iter().flat_map(|r| r.to_le_bytes()).collect();
    let base = f.eax >> 8 & 0xF;
    let family = if base == 0xF { base + (f.eax >> 20 & 0xFF) } else { base };
    profiles::runs_znver3(&String::from_utf8_lossy(&vendor), family)
}

// ---------------------------------------------------------------- window

struct Ui {
    font: HFONT,
    title_font: HFONT,
    scale: f32,
}

static UI: OnceLock<(isize, isize, u32)> = OnceLock::new(); // fonts as isize, scale*1000
static HW: OnceLock<Hardware> = OnceLock::new();

fn ui() -> Ui {
    let (f, t, s) = *UI.get().expect("ui set before the window");
    Ui { font: f as HFONT, title_font: t as HFONT, scale: s as f32 / 1000.0 }
}

unsafe fn control(parent: HWND, class: &str, text: &str, style: u32, rect: (i32, i32, i32, i32), id: i32, font: HFONT) -> HWND {
    let s = ui().scale;
    let px = |v: i32| (v as f32 * s).round() as i32;
    let (style, kind) = skin::style_for(class, WS_CHILD | WS_VISIBLE | style);
    let (c, t) = (w(class), w(text));
    // SAFETY: child window of a live parent; the strings outlive the call.
    unsafe {
        let h = CreateWindowExW(
            0,
            c.as_ptr(),
            t.as_ptr(),
            style,
            px(rect.0),
            px(rect.1),
            px(rect.2),
            px(rect.3),
            parent,
            id as isize as HMENU,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
        if let Some(kind) = kind {
            skin::register(h, parent, kind);
        }
        h
    }
}

fn checked(hwnd: HWND, id: i32) -> bool {
    // SAFETY: plain query on a live window.
    skin::checked(unsafe { GetDlgItem(hwnd, id) })
}

fn set_checked(hwnd: HWND, id: i32, on: bool) {
    // SAFETY: as above.
    skin::set_checked(unsafe { GetDlgItem(hwnd, id) }, on);
}

fn choice_from(hwnd: HWND) -> Choice {
    Choice {
        console: if checked(hwnd, ID_SERIES_X) { Console::SeriesX } else { Console::SeriesS },
        tier: if checked(hwnd, ID_HIGH) {
            Tier::High
        } else if checked(hwnd, ID_MID) {
            Tier::Mid
        } else {
            Tier::Low
        },
        preload: checked(hwnd, ID_PRELOAD),
        compat: checked(hwnd, ID_COMPAT),
        small_card: HW.get().is_none_or(|h| h.vram_mb <= 8 * 1024 + 512),
        diag: checked(hwnd, ID_DIAG),
        framegen: if checked(hwnd, ID_FG_NVIDIA) {
            FrameGen::Nvidia
        } else if checked(hwnd, ID_FG_FSR_LS) {
            FrameGen::AmdFsrLs
        } else if checked(hwnd, ID_FG_FSR) {
            FrameGen::AmdFsr
        } else if checked(hwnd, ID_FG_AMD) {
            FrameGen::Amd
        } else {
            FrameGen::Off
        },
        fgx: if checked(hwnd, ID_FGX_6) {
            6
        } else if checked(hwnd, ID_FGX_4) {
            4
        } else if checked(hwnd, ID_FGX_3) {
            3
        } else {
            2
        },
    }
}

fn message(hwnd: HWND, text: &str, error: bool) {
    let (t, c) = (w(text), w(&app_name()));
    // SAFETY: modal box over our window.
    unsafe {
        MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), if error { MB_ICONERROR } else { MB_ICONINFORMATION } | MB_OK);
    }
}

/// The F1 menu's saved console, picture, DLSS and frame cap would win over the launcher's.
fn clear_menu_overrides() {
    let home = std::env::var_os("VICTORY_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("victory")));
    let Some(home) = home else { return };
    for name in ["victory-settings.txt", "darner-settings.txt"] {
        let file = home.join(name);
        if let Ok(text) = std::fs::read_to_string(&file) {
            let stripped = profiles::strip_menu(&text);
            if stripped != text {
                let _ = std::fs::write(&file, stripped);
            }
        }
    }
}

fn size_text(bytes: u64) -> String {
    let mb = bytes >> 20;
    if mb >= 1024 { format!("{:.1} Go", mb as f64 / 1024.0).replace('.', ",") } else { format!("{mb} Mo") }
}

/// The apps of [`apps`]'s list that are running, closed once the user says yes. `false`: the
/// user cancelled, the game does not start.
fn close_apps(hwnd: HWND, keep_discord: bool) -> bool {
    let ini = read_ini();
    let found = apps::find(&apps::parse_names(ini_get(&ini, "close")), &apps::parse_names(ini_get(&ini, "keep")), keep_discord);
    if found.is_empty() {
        return true;
    }
    let summary = apps::summary(&found);
    let total: u64 = summary.iter().map(|(_, ram, _)| ram).sum();
    let lines: Vec<String> = summary.iter().map(|(name, ram, _)| format!("•  {name} ({})", size_text(*ram))).collect();
    let ask = w(&format!(
        "Ces applis tiennent environ {} de RAM, et de la mémoire de la carte graphique :\n\n{}\n\n\
         Oui : les fermer, puis jouer. Elles se ferment comme avec leur croix (les navigateurs \
         rouvrent leurs onglets au prochain lancement).\nNon : jouer sans les fermer.\nAnnuler : ne pas jouer.",
        size_text(total),
        lines.join("\n")
    ));
    let caption = w(&format!("{} : fermer les applis inutiles", app_name()));
    // SAFETY: modal box over our window.
    let answer = unsafe { MessageBoxW(hwnd, ask.as_ptr(), caption.as_ptr(), MB_YESNOCANCEL | MB_ICONQUESTION) };
    if answer == IDCANCEL {
        return false;
    }
    if answer != IDYES {
        return true;
    }
    let closed = apps::close(&found, std::time::Duration::from_secs(8));
    let path = base_dir().join(format!("{} apps.log", app_name()));
    let entry = format!(
        "{} {} processes: {} closed, {} ended, left: {}\r\n",
        stamp(),
        found.len(),
        closed.gone,
        closed.ended,
        if closed.left.is_empty() { "none".to_owned() } else { closed.left.join(", ") }
    );
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = std::io::Write::write_all(&mut f, entry.as_bytes());
    }
    if !closed.left.is_empty() {
        message(
            hwnd,
            &format!(
                "Restées ouvertes : {}.\n\nUne fenêtre attend peut-être une réponse (page non enregistrée), \
                 ou l'appli tourne en administrateur. Le jeu démarre quand même.",
                closed.left.join(", ")
            ),
            false,
        );
    }
    true
}

/// What JOUER opens in the Sonic look (F4) instead of the game.
const SONIC_VIDEO: &str = "https://www.youtube.com/watch?v=E4WlUXrJgy4";

fn shell_open(hwnd: HWND, target: &str, dir: Option<&Path>) -> bool {
    let (verb, file) = (w("open"), w(target));
    let dir = dir.map(|d| w(&d.to_string_lossy()));
    // SAFETY: NUL-terminated strings; Windows opens the file or link.
    let r = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            hwnd,
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    r as usize > 32
}

/// EN LIGNE: starts SixM, which signs in, prepares its own copy of the emulator and joins the server.
fn play_online(hwnd: HWND) {
    let ini = read_ini();
    let Some(exe) = online::sixm_exe(ini_get(&ini, "sixm")) else {
        if ask(
            hwnd,
            "SixM n'est pas installé.\n\n\
             SixM est le mode en ligne : il a son propre launcher, ton compte SixM et ses serveurs \
             (SixM Online). Installe-le depuis sa page, puis reviens cliquer sur EN LIGNE.\n\n\
             Ouvrir la page de téléchargement de SixM ?",
        ) {
            shell_open(hwnd, online::DOWNLOAD_PAGE, None);
        }
        return;
    };
    if checked(hwnd, ID_CLOSEAPPS) && !close_apps(hwnd, checked(hwnd, ID_DISCORD)) {
        return;
    }
    if !shell_open(hwnd, &exe.to_string_lossy(), exe.parent()) {
        message(hwnd, &format!("SixM ne s'est pas lancé : {}", exe.display()), true);
        return;
    }
    // SAFETY: our own window; SixM takes over from here.
    unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
}

fn play(hwnd: HWND) {
    if skin::sonic() {
        let (verb, url) = (w("open"), w(SONIC_VIDEO));
        // SAFETY: NUL-terminated strings; the default browser opens the link.
        unsafe {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                hwnd,
                verb.as_ptr(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        return;
    }
    let c = choice_from(hwnd);
    let mut p = paths(&read_ini());
    let use_zen3 = checked(hwnd, ID_ZEN3);
    let lowgfx = checked(hwnd, ID_LOWGFX);
    let native = checked(hwnd, ID_NATIVE);
    let rumble = checked(hwnd, ID_RUMBLE);
    let closeapps = checked(hwnd, ID_CLOSEAPPS);
    let fsr4full = checked(hwnd, ID_FSR4_HISTORY);
    save_ini(&c, use_zen3, lowgfx, native, checked(hwnd, ID_DISCORD), rumble, closeapps, fsr4full, checked(hwnd, ID_MODMENU), checked(hwnd, ID_RT), &p);
    // The Zen 3 build (fat LTO, target-cpu=znver3: `cargo build --profile zen3`) where it was made and
    // this CPU runs it; else the release build.
    let exe = emulator_exe(&p.repo);
    let package = exe.trim_end_matches(".exe");
    let zen3 = p.repo.join("target").join("zen3").join(exe);
    let build = if c.diag {
        "diag"
    } else if use_zen3 && zen3.is_file() && HW.get().is_some_and(|h| h.cpu_zen3) {
        "zen3"
    } else {
        "release"
    };
    let victory = if is_package(&p.repo) { p.repo.join("bin").join(exe) } else { p.repo.join("target").join(build).join(exe) };
    if !victory.is_file() {
        let how = if c.diag {
            format!("cargo build --locked --profile diag -p {package} --features diagnostics")
        } else {
            format!("cargo build --release --locked -p {package}")
        };
        message(hwnd, &format!("Introuvable : {}\n\nCompile-le dans {} avec :\n{how}", victory.display(), p.repo.display()), true);
        return;
    }
    if !p.game.is_file() {
        // A PC set up by VTA VI's setup has no game yet: its own dump is picked once, then kept
        // in the ini (`game=`).
        let Some(game) = pick_game(hwnd) else { return };
        p.game = game;
        save_ini(&c, use_zen3, lowgfx, native, checked(hwnd, ID_DISCORD), rumble, closeapps, fsr4full, checked(hwnd, ID_MODMENU), checked(hwnd, ID_RT), &p);
    }
    if !p.game.is_file() {
        message(hwnd, &format!("Introuvable : {}\n\nMets le chemin de ton dump dans {} (game=...).", p.game.display(), ini_name()), true);
        return;
    }
    if closeapps && !close_apps(hwnd, checked(hwnd, ID_DISCORD)) {
        return;
    }
    if is_larp(&p.repo) {
        // larp's host device needs Microsoft's Agility SDK runtime in `D3D12\` beside larp.exe
        // (its `agility.rs`, version 620); without it the device is not made and the title ends
        // at once, its console gone before anything can be read.
        let agility = victory.parent().map(|d| d.join("D3D12").join("D3D12Core.dll"));
        if agility.as_ref().is_none_or(|a| !a.is_file()) {
            let dir = victory.parent().map(|d| d.join("D3D12")).unwrap_or_default();
            message(
                hwnd,
                &format!(
                    "Introuvable : {}\\D3D12Core.dll\n\nlarp a besoin du runtime D3D12 Agility SDK 1.620 \
                     (paquet NuGet Microsoft.Direct3D.D3D12 1.620.2, dossier build\\native\\bin\\x64) : \
                     D3D12Core.dll et d3d12SDKLayers.dll dans ce dossier.",
                    dir.display()
                ),
                true,
            );
            return;
        }
        if is_more_better(&p.repo)
            && let Some((_, data)) = larp_dirs()
            && let Err(e) = more_better_data(&data)
        {
            message(hwnd, &format!("Tes saves n'ont pas pu être reliées à larp-more-better, le jeu n'est pas lancé :\n{e}"), true);
            return;
        }
        // larp keeps its settings and saves in its own folders: the VIctory menu file and the
        // title's settings in VIctory's saves are not its.
        let vram = HW.get().map_or(0, |h| h.vram_mb);
        let mut args = profiles::larp_args(&c, &p.game.to_string_lossy(), vram);
        // `stream=MB` in the ini: the title's streamed memory budget in place of the card's.
        profiles::set_stream_budget(&mut args, ini_get(&read_ini(), "stream"));
        let log = larp_log(&p.repo);
        let menu = checked(hwnd, ID_MODMENU).then(grp_menu).flatten().filter(|m| match modmenu::check(&m.exe, &m.pinned) {
            Ok(()) => true,
            Err(e) => {
                message(hwnd, &format!("Le mod menu ne sera pas lancé : {e}.\nLe jeu démarre sans lui."), true);
                false
            }
        });
        spawn_game_logged(hwnd, &victory, &args, &larp_env(&c, &p), &p.repo, false, log.as_deref(), menu);
        return;
    }
    clear_menu_overrides();
    // The title's own graphics settings lowered, or put back (the game is not running: it
    // would write its settings over ours).
    if let Some(data) = saves::title_data()
        && !saves::game_running()
        && let Err(e) = gamesettings::apply(&data, lowgfx)
    {
        message(hwnd, &format!("Les réglages graphiques du jeu n'ont pas pu être changés : {e}"), true);
    }
    let mut args = profiles::play_args(&c, &p.game.to_string_lossy());
    // The game's language (`lang=` in the ini), vodka and larp's `LARP_GAME_LANGUAGE`; before `extra`,
    // so a switch of the user's own still wins.
    if let Some(set) = language_switch(ini_get(&read_ini(), "lang")) {
        args.push("--set".into());
        args.push(set);
    }
    // `fps=22` in the ini: the title's own frames capped there (frame generation shows more).
    profiles::cap_fps(&mut args, ini_get(&read_ini(), "fps"));
    // `nofreeze=1` (Darner): a draw whose pipeline is not made yet is left out after the frame's
    // half second instead of holding the frame up to 10 s (DARNER_PIPELINE_WAIT_ALL, on in
    // Darner); passes over the screen too. Things may be missing for a moment instead.
    // `extra=NAME=VALUE;NAME=VALUE`: switches of the user's own, after the launcher's (they win).
    for s in ini_get(&read_ini(), "extra").unwrap_or("").split(';').map(str::trim).filter(|s| s.contains('=')) {
        args.push("--set".into());
        args.push(s.to_owned());
    }
    if is_darner(&p.repo) && ini_get(&read_ini(), "nofreeze") == Some("1") {
        for s in ["DARNER_PIPELINE_WAIT_ALL=0", "DARNER_SCREEN_WAIT_MS=0"] {
            args.push("--set".into());
            args.push(s.into());
        }
    }
    // Darner looks for AMD's files before it reads `--set`: the folder is also in its environment.
    let mut fsr_dir: Option<PathBuf> = None;
    if matches!(c.framegen, FrameGen::AmdFsr | FrameGen::AmdFsrLs) {
        // AMD's FSR 3 DLLs as the fork carries them (`amd-sdk`, or where `Get-AMD-FSR.cmd` puts them).
        let dir = p.repo.join("amd-sdk").join("FidelityFX").join("bin");
        if !dir.join("amd_fidelityfx_framegeneration_dx12.dll").is_file() {
            message(
                hwnd,
                &format!("Fichiers FSR 3 d'AMD introuvables dans {}.\nLance Get-AMD-FSR.cmd dans le dossier du fork.", dir.display()),
                true,
            );
            return;
        }
        args.push("--set".into());
        args.push(format!("VICTORY_FIDELITYFX_DIR={}", dir.display()));
        fsr_dir = Some(dir);
    }
    if native {
        // Device methods 0x218 (compute, the xmem fork's tested list) and 0x1c8 (graphics, all).
        args.push("--set".into());
        args.push("VICTORY_NATIVE_COMPUTE=1".into());
        let list = p.repo.join("config").join("native-compute.txt");
        if list.is_file() {
            args.push("--set".into());
            args.push(format!("VICTORY_NATIVE_COMPUTE_ONLY={}", list.display()));
        }
        args.push("--set".into());
        args.push("VICTORY_NATIVE_GRAPHICS=1".into());
    }
    if !rumble {
        args.push("--set".into());
        args.push("VICTORY_RUMBLE=0".into());
    }
    // The title's own upscaler is the console's FSR 4 (1280x720 to 1920x1080), under FSR 3's
    // frame generation. Its history is reset every frame unless this is on (`VICTORY_FSR_RESET`,
    // `fidelityfx.rs`): temporal FSR 4, steadier edges, but trails behind walking characters were
    // seen with it on the RX 6650 XT (2026-12-02).
    if fsr4full {
        args.push("--set".into());
        args.push("VICTORY_FSR_RESET=0".into());
    }
    let lossless = matches!(c.framegen, FrameGen::Amd | FrameGen::AmdFsrLs);
    if lossless && !lsfg::ensure_running() {
        message(hwnd, "Lossless Scaling n'a pas pu être lancé (il vient de Steam) : le jeu démarre sans frame generation.", true);
    }
    let env: Vec<(String, String)> =
        fsr_dir.iter().map(|d| ("DARNER_FIDELITYFX_DIR".to_owned(), d.display().to_string())).collect();
    spawn_game(hwnd, &victory, &args, &env, &p.repo, lossless);
}

/// larp's log of this run: `<repo>\logs\play.log`, the run before kept as `play-prev.log` (as its
/// own `launch.ps1` writes it, so a crash's lines are there to read after its window is gone).
fn larp_log(repo: &Path) -> Option<PathBuf> {
    let logs = repo.join("logs");
    std::fs::create_dir_all(&logs).ok()?;
    let log = logs.join("play.log");
    if log.is_file() {
        let _ = std::fs::rename(&log, logs.join("play-prev.log"));
    }
    Some(log)
}

/// Starts the emulator in a console of its own. The launcher's window goes; with Lossless
/// Scaling or Discord it stays, hidden, until the game ends.
fn spawn_game(hwnd: HWND, exe: &Path, args: &[String], env: &[(String, String)], dir: &Path, lossless: bool) {
    spawn_game_logged(hwnd, exe, args, env, dir, lossless, None, None);
}

/// The grp menu to start in the world: `modmenu_exe=` (default `downloads\grp-menu-v1\...\Z-ROX.exe`
/// beside the launcher) and the SHA-256 it must have, `modmenu_sha256=` (default the V1's).
struct GrpMenu {
    exe: PathBuf,
    pinned: String,
}

fn grp_menu() -> Option<GrpMenu> {
    let ini = read_ini();
    let exe = ini_get(&ini, "modmenu_exe").filter(|v| !v.trim().is_empty()).map_or_else(|| modmenu::default_exe(&base_dir()), PathBuf::from);
    let pinned = ini_get(&ini, "modmenu_sha256").filter(|v| !v.trim().is_empty()).unwrap_or(modmenu::PINNED_SHA256).trim().to_owned();
    Some(GrpMenu { exe, pinned })
}

/// [`spawn_game`], its output written to `log` (no console then: it would stay empty); with `menu`,
/// the grp menu started once the log says the player is in the world (the launcher stays, hidden).
#[allow(clippy::too_many_arguments)]
fn spawn_game_logged(
    hwnd: HWND,
    exe: &Path,
    args: &[String],
    env: &[(String, String)],
    dir: &Path,
    lossless: bool,
    log: Option<&Path>,
    menu: Option<GrpMenu>,
) {
    let menu = menu.zip(log.map(Path::to_path_buf));
    // Discord's "Joue à GTA VI": the launcher stays, hidden, while the game runs.
    let discord_id = ini_get(&read_ini(), "discord")
        .and_then(discord::client_id)
        .filter(|_| checked(hwnd, ID_DISCORD))
        .map(str::to_owned);
    let mut command = std::process::Command::new(exe);
    command.args(args).envs(env.iter().map(|(k, v)| (k, v))).current_dir(dir);
    let file = log.and_then(|l| std::fs::File::create(l).ok());
    match file.as_ref().and_then(|f| f.try_clone().ok().map(|g| (f, g))) {
        Some((out, err)) => {
            command.stdout(out.try_clone().map_or(std::process::Stdio::null(), std::process::Stdio::from));
            command.stderr(std::process::Stdio::from(err));
            command.creation_flags(CREATE_NO_WINDOW);
        }
        None => {
            command.creation_flags(CREATE_NEW_CONSOLE);
        }
    }
    // A real-progress save in the game: each save the game makes goes into it as it plays.
    let progress = save_data().filter(|d| matches!(saves::active(d), Some((saves::Kind::Progress, _))));
    let slot = progress.as_deref().and_then(saves::active).map(|(_, name)| name);
    match command.spawn() {
        Ok(mut child) => {
            // The window goes; the launcher stays, hidden, until the game ends (its play time is
            // counted), and longer when Lossless Scaling or the grp menu is still being set up.
            let h = hwnd as isize;
            let pid = child.id();
            let clock = apps::Process::open(pid).map(|game| {
                let file = playtime_file();
                std::thread::spawn(move || playtime::count(&file, slot.as_deref(), || game.runs_after(60_000)))
            });
            let keep = progress.zip(apps::Process::open(pid)).map(|(data, game)| {
                let share = share_dir();
                std::thread::spawn(move || {
                    let log = |line: &str| {
                        let path = base_dir().join(format!("{} saves.log", app_name()));
                        let entry = format!("{} {line}\r\n", stamp());
                        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                            let _ = std::io::Write::write_all(&mut f, entry.as_bytes());
                        }
                    };
                    saves::keep_progress(&data, &share, || game.runs_after(3000), log);
                })
            });
            // SAFETY: our own window.
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            std::thread::spawn(move || {
                let grp = menu.map(|(m, log)| {
                    std::thread::spawn(move || {
                        let say = |line: &str| {
                            let path = base_dir().join(format!("{} modmenu.log", app_name()));
                            let entry = format!("{} {line}\r\n", stamp());
                            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                                let _ = std::io::Write::write_all(&mut f, entry.as_bytes());
                            }
                        };
                        modmenu::watch(pid, &log, &m.exe, &m.pinned, &say);
                    })
                });
                let presence = discord_id.map(|id| {
                    std::thread::spawn(move || {
                        let log = |line: &str| {
                            let path = base_dir().join(format!("{} discord.log", app_name()));
                            let entry = format!("{} {line}\r\n", stamp());
                            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                                let _ = std::io::Write::write_all(&mut f, entry.as_bytes());
                            }
                        };
                        discord::while_running(&id, &mut child, "En jeu", log);
                    })
                });
                if lossless {
                    lsfg::follow_game();
                }
                if let Some(t) = presence {
                    let _ = t.join();
                }
                if let Some(t) = grp {
                    let _ = t.join();
                }
                if let Some(t) = keep {
                    let _ = t.join();
                }
                if let Some(t) = clock {
                    let _ = t.join();
                }
                // SAFETY: a message to our own window (or nothing, if it went).
                unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0) };
            });
        }
        Err(e) => message(hwnd, &format!("Le jeu n'a pas démarré : {e}"), true),
    }
}

// ---------------------------------------------------------------- saves

/// The game's data folder the save section reads and writes: larp's own
/// (`%LOCALAPPDATA%\larp-vta-test\data\7952987A`, its `LARP_DATA_DIR`) when the ini's repo is larp, else
/// VIctory's (or Darner's, under `VICTORY_HOME`). A save put in VIctory's folder is not one larp loads.
fn save_data() -> Option<PathBuf> {
    if is_larp(&paths(&read_ini()).repo) {
        return larp_dirs().map(|(_, data)| data.join("7952987A"));
    }
    saves::title_data()
}

/// `<game folder>\Saves`: also where the fork's F1 menu lists saves for IMPORT SAVE. With `home=`,
/// `<home>\Saves`: two builds writing the same real-progress save would undo each other's.
fn share_dir() -> PathBuf {
    let ini = read_ini();
    share_of(&ini, &paths(&ini).game)
}

fn share_of(ini: &[(String, String)], game: &Path) -> PathBuf {
    if let Some(home) = ini_home(ini) {
        return home.join("Saves");
    }
    game.parent().map_or_else(|| base_dir().join("Saves"), |d| d.join("Saves"))
}

fn stamp() -> String {
    // SAFETY: plain query into a local.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

fn set_text(hwnd: HWND, id: i32, text: &str) {
    let t = w(text);
    // SAFETY: child of a live window.
    unsafe {
        SetWindowTextW(GetDlgItem(hwnd, id), t.as_ptr());
        skin::text_changed(GetDlgItem(hwnd, id));
    }
}

fn fill_list(hwnd: HWND, id: i32, lines: &[String]) {
    // SAFETY: list box of a live window; the strings outlive each call.
    unsafe {
        let list = GetDlgItem(hwnd, id);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for l in lines {
            let line = w(l);
            SendMessageW(list, LB_ADDSTRING, 0, line.as_ptr() as LPARAM);
        }
    }
}

fn refresh_saves(hwnd: HWND) {
    let share = share_dir();
    // The saves added by hand first, the launcher's own backups after them.
    let (mut fun, backups): (Vec<_>, Vec<_>) = saves::list(&share).into_iter().partition(|e| !e.name.starts_with("backup "));
    fun.extend(backups);
    let progress = saves::list_progress(&share);
    let data = save_data();
    let active = data.as_deref().and_then(saves::active);
    let current = data.as_deref().map_or_else(|| "?".into(), saves::current);
    let what = match &active {
        Some((saves::Kind::Progress, n)) => format!("   (vraie progression « {n} »)"),
        Some((saves::Kind::Fun, n)) => format!("   (fun save « {n} »)"),
        None => String::new(),
    };
    set_text(hwnd, ID_SAVE_CURRENT, &format!("Dans le jeu : {current}{what}"));
    let time = playtime::read(&playtime_file());
    set_text(hwnd, ID_GRP_SAVES, &format!("Saves   —   temps de jeu : {}", playtime::hours(time.total)));
    let is_on = |kind: saves::Kind, e: &saves::Entry| active.as_ref().is_some_and(|(k, n)| *k == kind && *n == e.name);
    let mark = |on: bool| if on { "▶ " } else { "" };
    let fun_lines: Vec<String> = fun
        .iter()
        .map(|e| format!("{}{}   —   {}", mark(is_on(saves::Kind::Fun, e)), e.description, e.name))
        .collect();
    let progress_lines: Vec<String> = progress
        .iter()
        .map(|e| {
            let played = playtime::hours(time.of_save(&e.name));
            format!("{}{}   —   {played}   —   {}", mark(is_on(saves::Kind::Progress, e)), e.name, e.description)
        })
        .collect();
    fill_list(hwnd, ID_SAVE_LIST, &fun_lines);
    fill_list(hwnd, ID_PROGRESS_LIST, &progress_lines);
    *SAVE_ENTRIES.lock().unwrap_or_else(|e| e.into_inner()) = fun;
    *PROGRESS_ENTRIES.lock().unwrap_or_else(|e| e.into_inner()) = progress;
}

/// The save picked in either list (one list's pick clears the other's).
fn selected_save(hwnd: HWND) -> Option<(saves::Kind, saves::Entry)> {
    // SAFETY: list boxes of a live window.
    let sel = |id: i32| unsafe { SendMessageW(GetDlgItem(hwnd, id), LB_GETCURSEL, 0, 0) };
    if let Ok(i) = usize::try_from(sel(ID_SAVE_LIST)) {
        return SAVE_ENTRIES.lock().unwrap_or_else(|e| e.into_inner()).get(i).cloned().map(|e| (saves::Kind::Fun, e));
    }
    if let Ok(i) = usize::try_from(sel(ID_PROGRESS_LIST)) {
        return PROGRESS_ENTRIES.lock().unwrap_or_else(|e| e.into_inner()).get(i).cloned().map(|e| (saves::Kind::Progress, e));
    }
    None
}

/// What happens to the game's save before another one takes its place ([`saves::park`]).
fn park_plan(data: &Path) -> String {
    match saves::active(data) {
        Some((saves::Kind::Progress, n)) if saves::progress_dir(&share_dir()).join(&n).is_dir() => {
            format!("Ta vraie progression « {n} » est d'abord enregistrée dans Saves\\Progression\\{n}.")
        }
        _ => format!(
            "La partie actuelle du jeu ({}) est d'abord sauvegardée dans Saves\\backup ....zip (dans les fun saves, pour revenir dessus).",
            saves::current(data)
        ),
    }
}

fn parked_text(p: &saves::Parked) -> String {
    match p {
        saves::Parked::Progress(n) => format!("Progression « {n} » enregistrée."),
        saves::Parked::Backup(b) => format!("Ancienne partie sauvegardée : {b}"),
        saves::Parked::Nothing => String::new(),
    }
}

fn ask(hwnd: HWND, text: &str) -> bool {
    let (t, c) = (w(text), w(&app_name()));
    // SAFETY: modal box over our window.
    unsafe { MessageBoxW(hwnd, t.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONQUESTION) == IDYES }
}

/// The game's data folder, when the game is closed (it holds its saves and would write over them).
fn saves_ready(hwnd: HWND) -> Option<PathBuf> {
    if saves::game_running() {
        message(hwnd, "Le jeu est ouvert : ferme-le d'abord (il réécrirait sa partie par-dessus).", true);
        return None;
    }
    let data = save_data();
    if data.is_none() {
        message(hwnd, "Dossier des saves du jeu introuvable (%LOCALAPPDATA%).", true);
    }
    data
}

/// The progress of the last run goes into its real-progress save (when the launcher opens and
/// closes, the game closed).
fn sync_progress(hwnd: HWND) {
    let Some(data) = save_data() else { return };
    if !matches!(saves::active(&data), Some((saves::Kind::Progress, _))) || saves::game_running() {
        return;
    }
    if let Err(e) = saves::sync_active(&data, &share_dir()) {
        message(hwnd, &format!("La vraie progression n'a pas pu être enregistrée : {e}"), true);
    }
}

fn new_game(hwnd: HWND) {
    let Some(data) = saves_ready(hwnd) else { return };
    let share = share_dir();
    let name = saves::next_progress_name(&share);
    if !ask(
        hwnd,
        &format!(
            "Commencer une nouvelle partie « {name} » (vraie progression) ?\n\n{}\n\nLe jeu n'aura plus de partie à charger : \
             il repart du début. Ta progression sera gardée dans Saves\\Progression\\{name}.",
            park_plan(&data)
        ),
    ) {
        return;
    }
    match saves::new_game(&data, &share, &stamp()) {
        Ok((name, parked)) => {
            refresh_saves(hwnd);
            message(
                hwnd,
                &format!("« {name} » est prête : clique sur JOUER et lance une nouvelle partie dans le jeu.\n{}", parked_text(&parked)),
                false,
            );
        }
        Err(e) => {
            refresh_saves(hwnd);
            message(hwnd, &format!("La nouvelle partie n'a pas été créée : {e}"), true);
        }
    }
}

fn pick_file(hwnd: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    let filter: Vec<u16> = "Saves (*.zip)\0*.zip\0Tous les fichiers\0*.*\0\0".encode_utf16().collect();
    let title = w("Choisir une save à ajouter");
    // SAFETY: the buffers live through the modal call.
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return None;
        }
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

/// The game's `game_scarlett_master.exe`, picked in a file dialog (the folder of the player's own
/// dump); `None` when the dialog is closed.
fn pick_game(hwnd: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    let filter: Vec<u16> =
        "Jeu (game_scarlett_master.exe)\0game_scarlett_master.exe\0Programmes (*.exe)\0*.exe\0\0".encode_utf16().collect();
    let title = w("Choisis game_scarlett_master.exe dans le dossier de ton jeu");
    // SAFETY: the buffers live through the modal call.
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return None;
        }
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

fn add_save(hwnd: HWND) {
    let Some(file) = pick_file(hwnd) else { return };
    match saves::add(&share_dir(), &file) {
        Ok(to) => {
            refresh_saves(hwnd);
            let known = SAVE_ENTRIES.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|e| e.path == to);
            if !known {
                message(hwnd, "Fichier copié, mais il n'a pas de partie lisible dedans (aucun conteneur de save trouvé).", true);
            }
        }
        Err(e) => message(hwnd, &format!("La save n'a pas été ajoutée : {e}"), true),
    }
}

fn use_save(hwnd: HWND) {
    let Some((kind, entry)) = selected_save(hwnd) else {
        message(hwnd, "Choisis d'abord une save dans une des deux listes.", false);
        return;
    };
    let Some(data) = saves_ready(hwnd) else { return };
    let question = match kind {
        saves::Kind::Fun => format!(
            "Jouer avec la fun save « {} » ({}) ?\n\n{}\n\nLe fichier de la fun save ne change jamais : ce que tu y joues part \
             dans un backup quand tu changes de save.",
            entry.name,
            entry.description,
            park_plan(&data)
        ),
        saves::Kind::Progress => format!(
            "Reprendre ta vraie progression « {} » ({}) ?\n\n{}",
            entry.name,
            entry.description,
            park_plan(&data)
        ),
    };
    if !ask(hwnd, &question) {
        return;
    }
    match saves::install(&entry, kind, &data, &share_dir(), &stamp()) {
        Ok(parked) => {
            refresh_saves(hwnd);
            message(hwnd, &format!("C'est en place : {}.\n{}", entry.name, parked_text(&parked)), false);
        }
        Err(e) => {
            refresh_saves(hwnd);
            message(hwnd, &format!("La save n'a pas été mise en place : {e}"), true);
        }
    }
}

fn open_saves_folder() {
    let share = share_dir();
    let _ = std::fs::create_dir_all(&share);
    let _ = std::process::Command::new("explorer.exe").arg(&share).spawn();
}

// ---------------------------------------------------------------- mods

/// The emulator's folder (where it loads `mods\` and VISE from): `bin\` in a package, the release
/// build's in a larp or VODKA tree; `None` for VIctory and Darner.
fn emulator_dir(repo: &Path) -> Option<PathBuf> {
    if is_package(repo) {
        Some(repo.join("bin"))
    } else if is_larp(repo) {
        Some(repo.join("target").join("release"))
    } else {
        None
    }
}

/// The lines of the Mods window's list, in its order.
static MOD_ITEMS: Mutex<Vec<mods::Item>> = Mutex::new(Vec::new());
/// The open Mods window (0: none) and the window it belongs to.
static MODS_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static MODS_OWNER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// The Mods window's client size, in 96-dpi units.
const MODS_SIZE: (i32, i32) = (680, 440);

/// The game's languages: one per language of the `<Resources>` in its `MicrosoftGame.Config`
/// (code given to the game, name in the menu, name on the button). "auto": Windows' own.
const LANGUAGES: [(&str, &str, &str); 13] = [
    ("auto", "Auto (langue de Windows)", "Auto"),
    ("fr-FR", "Français", "Français"),
    ("en-US", "English", "English"),
    ("de-DE", "Deutsch", "Deutsch"),
    ("it-IT", "Italiano", "Italiano"),
    ("es-ES", "Español (España)", "Español"),
    ("es-MX", "Español (México)", "Español MX"),
    ("pt-BR", "Português (Brasil)", "Português BR"),
    ("pt-PT", "Português (Portugal)", "Português PT"),
    ("pl-PL", "Polski", "Polski"),
    ("ru-RU", "Русский", "Русский"),
    ("ko-KR", "한국어", "한국어"),
    ("zh-TW", "中文 (繁體)", "中文"),
];

/// `lang=` in the ini as one of [`LANGUAGES`] (its index); anything else is "auto".
fn language_index(lang: Option<&str>) -> usize {
    lang.and_then(|l| LANGUAGES.iter().position(|(code, _, _)| code.eq_ignore_ascii_case(l.trim()))).unwrap_or(0)
}

fn language_button_text(lang: Option<&str>) -> String {
    format!("Langue : {}", LANGUAGES[language_index(lang)].2)
}

/// The `--set` that gives the game its language, none for "auto".
fn language_switch(lang: Option<&str>) -> Option<String> {
    match language_index(lang) {
        0 => None,
        i => Some(format!("LARP_GAME_LANGUAGE={}", LANGUAGES[i].0)),
    }
}

/// The language button: a menu of [`LANGUAGES`] under it, the one picked kept in the ini.
fn pick_language(hwnd: HWND) {
    let now = language_index(ini_get(&read_ini(), "lang"));
    // SAFETY: a menu of our own, destroyed here; our own window's button.
    let picked = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (i, (_, name, _)) in LANGUAGES.iter().enumerate() {
            let label = w(name);
            let flags = MF_STRING | if i == now { MF_CHECKED } else { 0 };
            AppendMenuW(menu, flags, i + 1, label.as_ptr());
            if i == 0 {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            }
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(GetDlgItem(hwnd, ID_LANG), &mut r);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN, r.left, r.top, 0, hwnd, std::ptr::null());
        DestroyMenu(menu);
        cmd
    };
    if picked <= 0 {
        return;
    }
    let code = LANGUAGES[picked as usize - 1].0;
    set_ini_key("lang", code);
    set_text(hwnd, ID_LANG, &language_button_text(Some(code)));
}

/// The caps offered on the title's own frames (`fps=` in the ini; frame generation comes on top):
/// the value kept, its name in the menu, its name on the button. No value: the title's own cap.
const FPS_CAPS: [(&str, &str, &str); 7] = [
    ("", "Celle du jeu (30 fps)", "jeu"),
    ("1000", "Sans limite", "aucune"),
    ("30", "30 fps", "30"),
    ("40", "40 fps", "40"),
    ("60", "60 fps", "60"),
    ("90", "90 fps", "90"),
    ("120", "120 fps", "120"),
];

/// `fps=` as a whole number of frames a second the emulators take (1 to 1000), else none.
fn fps_cap(fps: Option<&str>) -> Option<u32> {
    fps.and_then(|f| f.trim().parse().ok()).filter(|f| (1..=1000).contains(f))
}

/// The button's text; a cap written by hand in the ini shows as its number.
fn fps_button_text(fps: Option<&str>) -> String {
    let value = fps_cap(fps).map(|f| f.to_string()).unwrap_or_default();
    let name = FPS_CAPS.iter().find(|(v, _, _)| *v == value).map_or(value.as_str(), |(_, _, n)| n);
    format!("Limite fps : {name}")
}

/// The cap's button: a menu of [`FPS_CAPS`], the one picked kept in the ini.
fn pick_fps(hwnd: HWND) {
    let now = fps_cap(ini_get(&read_ini(), "fps")).map(|f| f.to_string()).unwrap_or_default();
    // SAFETY: a menu of our own, destroyed here; our own window's button.
    let picked = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (i, (value, name, _)) in FPS_CAPS.iter().enumerate() {
            let label = w(name);
            AppendMenuW(menu, MF_STRING | if *value == now { MF_CHECKED } else { 0 }, i + 1, label.as_ptr());
            if i == 1 {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            }
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(GetDlgItem(hwnd, ID_FPS), &mut r);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_LEFTALIGN, r.left, r.bottom, 0, hwnd, std::ptr::null());
        DestroyMenu(menu);
        cmd
    };
    if picked <= 0 {
        return;
    }
    let value = FPS_CAPS[picked as usize - 1].0;
    set_ini_key("fps", value);
    set_text(hwnd, ID_FPS, &fps_button_text(Some(value)));
}

/// The levels offered for the controller's own speaker (`padvol=`, percent): the value kept, its
/// name in the menu.
const PAD_VOLUMES: [(u32, &str); 6] = [
    (100, "100 % (normal)"),
    (75, "75 %"),
    (50, "50 %"),
    (30, "30 %"),
    (15, "15 %"),
    (0, "Coupé (appels et radio sortent avec le son du jeu)"),
];

/// `padvol=` in percent, 0 to 100; anything else is 100, the title's own level.
fn pad_volume(value: Option<&str>) -> u32 {
    value.and_then(|v| v.trim().parse().ok()).filter(|v| *v <= 100).unwrap_or(100)
}

/// The controller's vibration and speaker, as skuza and larp-more-better take them. The speaker's
/// level goes down to -24 dB there; off, its sounds play on the main output.
fn pad_env(rumble: bool, volume: u32) -> Vec<(String, String)> {
    let mut env = Vec::new();
    if !rumble {
        env.push(("LARP_RUMBLE".into(), "0".into()));
    }
    match volume {
        0 => env.push(("LARP_DS_SPEAKER".into(), "0".into())),
        1..=99 => env.push(("LARP_DS_SPEAKER_GAIN_DB".into(), format!("{:.1}", (20.0 * (f64::from(volume) / 100.0).log10()).max(-24.0)))),
        _ => {}
    }
    env
}

fn pad_volume_text(volume: u32) -> String {
    if volume == 0 { "Son manette : coupé".into() } else { format!("Son manette : {volume} %") }
}

/// The speaker's button: a menu of [`PAD_VOLUMES`], the one picked kept in the ini.
fn pick_pad_volume(hwnd: HWND) {
    let now = pad_volume(ini_get(&read_ini(), "padvol"));
    // SAFETY: a menu of our own, destroyed here; our own window's button.
    let picked = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (i, (value, name)) in PAD_VOLUMES.iter().enumerate() {
            let label = w(name);
            AppendMenuW(menu, MF_STRING | if *value == now { MF_CHECKED } else { 0 }, i + 1, label.as_ptr());
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(GetDlgItem(hwnd, ID_PAD_VOLUME), &mut r);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_LEFTALIGN, r.left, r.bottom, 0, hwnd, std::ptr::null());
        DestroyMenu(menu);
        cmd
    };
    if picked <= 0 {
        return;
    }
    let value = PAD_VOLUMES[picked as usize - 1].0;
    set_ini_key("padvol", &value.to_string());
    set_text(hwnd, ID_PAD_VOLUME, &pad_volume_text(value));
}

/// The name the window shows: "SONIC" in the Sonic look (F4), else the launcher's own.
fn shown_name() -> String {
    if skin::sonic() { "SONIC".to_owned() } else { app_name() }
}

/// F4: the Sonic look (blue, gold rings, "SONIC" as the title) or back to the usual one
/// (`sonic=1` / `sonic=0` in the ini).
fn toggle_sonic(hwnd: HWND) {
    let on = !skin::sonic();
    skin::set_sonic(on);
    set_ini_key("sonic", if on { "1" } else { "0" });
    set_text(hwnd, ID_TITLE, &shown_name());
    let caption = w(&shown_name());
    // SAFETY: our own window.
    unsafe { SetWindowTextW(hwnd, caption.as_ptr()) };
    restyle(hwnd);
}

/// F8: hides the VI picture top right, or shows it again (`logo=0` / `logo=1` in the ini).
fn toggle_logo(hwnd: HWND) {
    // SAFETY: our own window's picture control.
    unsafe {
        let pic = GetDlgItem(hwnd, ID_LOGO);
        if pic.is_null() {
            return;
        }
        let show = IsWindowVisible(pic) == 0;
        ShowWindow(pic, if show { SW_SHOW } else { SW_HIDE });
        set_ini_key("logo", if show { "1" } else { "0" });
    }
}

/// The look picked with Clair / Sombre: kept in the ini, given to the open windows at once.
fn choose_theme(hwnd: HWND, dark: bool) {
    theme::set_dark(dark);
    set_ini_key("theme", theme::setting());
    set_checked(hwnd, ID_THEME_LIGHT, !dark);
    set_checked(hwnd, ID_THEME_DARK, dark);
    restyle(hwnd);
}

/// The open windows drawn again in the current look (light or dark, sunset or Sonic).
fn restyle(hwnd: HWND) {
    // The logo again, on the new background.
    let s = ui().scale;
    // SAFETY: our own window's picture control; the bitmap it held before is let go.
    unsafe {
        let pic = GetDlgItem(hwnd, ID_LOGO);
        if !pic.is_null()
            && let Some((bitmap, icon, _, _)) = logo::load((140.0 * s) as i32, (117.0 * s) as i32, skin::top_colour())
        {
            let old = SendMessageW(pic, STM_SETIMAGE, IMAGE_BITMAP as WPARAM, bitmap as LPARAM);
            if old != 0 {
                DeleteObject(old as HGDIOBJ);
            }
            if !icon.is_null() {
                DestroyIcon(icon);
            }
        }
    }
    theme::apply(hwnd);
    for window in [&MODS_WINDOW, &SERVERS_WINDOW] {
        let window = window.load(std::sync::atomic::Ordering::Relaxed);
        if window != 0 {
            theme::apply(window as HWND);
        }
    }
}

fn open_mods(owner: HWND) {
    use std::sync::atomic::Ordering::Relaxed;
    if emulator_dir(&paths(&read_ini()).repo).is_none() {
        message(owner, "Les mods marchent avec skuza et larp : ce launcher lance un autre émulateur.", true);
        return;
    }
    let open = MODS_WINDOW.load(Relaxed);
    if open != 0 {
        // SAFETY: our own window.
        unsafe { SetForegroundWindow(open as HWND) };
        return;
    }
    MODS_OWNER.store(owner as isize, Relaxed);
    let hwnd = owned_window(owner, "VtaViMods", mods_wndproc, "Mods", MODS_SIZE);
    if !hwnd.is_null() {
        MODS_WINDOW.store(hwnd as isize, Relaxed);
    }
}

/// Makes a window of ours over the middle of `owner`, which waits until it is closed.
fn owned_window(
    owner: HWND,
    class: &str,
    proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    name: &str,
    size: (i32, i32),
) -> HWND {
    let class = w(class);
    // SAFETY: our own windows; the class is made once (again, Windows refuses it and keeps the first).
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(std::ptr::null()),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        let s = ui().scale;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut r = RECT { left: 0, top: 0, right: (size.0 as f32 * s) as i32, bottom: (size.1 as f32 * s) as i32 };
        AdjustWindowRectEx(&mut r, style, 0, 0);
        let mut at: RECT = std::mem::zeroed();
        GetWindowRect(owner, &mut at);
        let (wd, ht) = (r.right - r.left, r.bottom - r.top);
        let title = w(&format!("{} — {name}", app_name()));
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            style | WS_VISIBLE,
            (at.left + at.right - wd) / 2,
            (at.top + at.bottom - ht) / 2,
            wd,
            ht,
            owner,
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if !hwnd.is_null() {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(owner, 0);
        }
        hwnd
    }
}

fn mods_exe_dir() -> Option<PathBuf> {
    emulator_dir(&paths(&read_ini()).repo)
}

fn refresh_mods(hwnd: HWND) {
    let items = mods_exe_dir().map(|d| mods::list(&d)).unwrap_or_default();
    let lines: Vec<String> = if items.is_empty() {
        vec!["Aucun mod pour l'instant : clique sur « Ajouter un mod… ».".to_owned()]
    } else {
        items
            .iter()
            .map(|i| format!("[{}]   {}   ({})", if i.enabled { "activé" } else { "désactivé" }, i.name, i.kind.label()))
            .collect()
    };
    fill_list(hwnd, ID_M_LIST, &lines);
    *MOD_ITEMS.lock().unwrap_or_else(|e| e.into_inner()) = items;
}

fn selected_mod(hwnd: HWND) -> Option<mods::Item> {
    // SAFETY: a list box of our own window.
    let sel = unsafe { SendMessageW(GetDlgItem(hwnd, ID_M_LIST), LB_GETCURSEL, 0, 0) };
    let items = MOD_ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    usize::try_from(sel).ok().and_then(|i| items.get(i).cloned())
}

/// Whether the mods can be changed now: not while the game runs (it holds the files it loaded).
fn mods_changeable(hwnd: HWND) -> bool {
    if saves::game_running() {
        message(hwnd, "Ferme le jeu avant de changer les mods : ils sont pris au lancement.", true);
        return false;
    }
    true
}

fn pick_mod(hwnd: HWND) -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    let filter: Vec<u16> = "Mods (*.dll, *.asi, *.luau, *.zip, *.7z, *.rar)\0*.dll;*.asi;*.luau;*.zip;*.7z;*.rar\0Tous les fichiers\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = w("Choisir un mod à ajouter");
    // SAFETY: the buffers live through the modal call.
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return None;
        }
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

fn add_mod(hwnd: HWND) {
    let Some(dir) = mods_exe_dir() else { return };
    if !mods_changeable(hwnd) {
        return;
    }
    let Some(file) = pick_mod(hwnd) else { return };
    match mods::add(&dir, &file) {
        Ok(said) => {
            refresh_mods(hwnd);
            message(hwnd, &format!("{said}\n\nIl se charge au prochain lancement du jeu."), false);
        }
        Err(e) => message(hwnd, &e, true),
    }
}

fn toggle_mod(hwnd: HWND) {
    let Some(item) = selected_mod(hwnd) else {
        message(hwnd, "Choisis d'abord un mod dans la liste.", false);
        return;
    };
    if !mods_changeable(hwnd) {
        return;
    }
    if let Err(e) = mods::set_enabled(&item, !item.enabled) {
        message(hwnd, &e, true);
    }
    // The same line picked again after the list is filled.
    // SAFETY: a list box of our own window.
    let sel = unsafe { SendMessageW(GetDlgItem(hwnd, ID_M_LIST), LB_GETCURSEL, 0, 0) };
    refresh_mods(hwnd);
    // SAFETY: as above.
    unsafe { SendMessageW(GetDlgItem(hwnd, ID_M_LIST), LB_SETCURSEL, sel as WPARAM, 0) };
}

fn remove_mod(hwnd: HWND) {
    let Some(item) = selected_mod(hwnd) else {
        message(hwnd, "Choisis d'abord un mod dans la liste.", false);
        return;
    };
    if item.kind == mods::Kind::Vise {
        message(hwnd, "VISE se désactive ici, il ne se supprime pas : ses fichiers sont à côté de l'émulateur.", false);
        return;
    }
    if !mods_changeable(hwnd) || !ask(hwnd, &format!("Mettre {} à la corbeille ?", item.name)) {
        return;
    }
    if let Err(e) = mods::remove(&item) {
        message(hwnd, &e, true);
    }
    refresh_mods(hwnd);
}

fn open_mods_folder() {
    let Some(dir) = mods_exe_dir() else { return };
    let dir = mods::native_dir(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
}

fn close_mods(hwnd: HWND) {
    use std::sync::atomic::Ordering::Relaxed;
    let owner = MODS_OWNER.load(Relaxed) as HWND;
    // SAFETY: our own windows; the owner is enabled again before this one goes, so it gets the focus.
    unsafe {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(owner, 1);
        DestroyWindow(hwnd);
        SetForegroundWindow(owner);
    }
}

unsafe extern "system" fn mods_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(r) = skin_message(hwnd, msg, wparam, lparam) {
        return r;
    }
    match msg {
        WM_CREATE => {
            let font = ui().font;
            let dir = mods_exe_dir().map(|d| mods::native_dir(&d).display().to_string()).unwrap_or_default();
            let info = format!(
                "Dossier des mods : {dir}\nAjoute un .dll, .asi, .luau (VISE) ou une archive .zip, .7z ou .rar : le mod se charge au \
                 prochain lancement du jeu. Un mod fait tourner du code sur ton PC : n'ajoute que des mods de confiance."
            );
            let list = WS_BORDER | WS_VSCROLL | WS_TABSTOP | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32;
            // SAFETY: children of the window being made.
            unsafe {
                let info = control(hwnd, "STATIC", &info, SS_LEFT, (20, 16, 640, 62), ID_M_INFO, font);
                skin::register(info, hwnd, skin::Kind::Dim);
                control(hwnd, "LISTBOX", "", list, (24, 92, 632, 284), ID_M_LIST, font);
                control(hwnd, "BUTTON", "Ajouter un mod…", WS_TABSTOP | WS_GROUP, (16, 392, 140, 32), ID_M_ADD, font);
                control(hwnd, "BUTTON", "Activer / désactiver", WS_TABSTOP, (164, 392, 150, 32), ID_M_TOGGLE, font);
                control(hwnd, "BUTTON", "Supprimer", WS_TABSTOP, (322, 392, 100, 32), ID_M_REMOVE, font);
                control(hwnd, "BUTTON", "Ouvrir le dossier", WS_TABSTOP, (430, 392, 126, 32), ID_M_OPEN, font);
                control(hwnd, "BUTTON", "Fermer", WS_TABSTOP, (564, 392, 100, 32), ID_M_CLOSE, font);
            }
            refresh_mods(hwnd);
            theme::apply(hwnd);
            skin::fade_in(hwnd);
            0
        }
        WM_COMMAND => {
            let code = ((wparam >> 16) & 0xffff) as u32;
            // BN_CLICKED: a switch or a choice of ours changes first.
            if code == 0 && lparam != 0 {
                skin::clicked(lparam as HWND);
            }
            match (wparam & 0xffff) as i32 {
                ID_M_ADD => add_mod(hwnd),
                ID_M_TOGGLE => toggle_mod(hwnd),
                ID_M_LIST if code == LBN_DBLCLK => toggle_mod(hwnd),
                ID_M_REMOVE => remove_mod(hwnd),
                ID_M_OPEN => open_mods_folder(),
                ID_M_CLOSE => close_mods(hwnd),
                _ => {}
            }
            0
        }
        // Back to the list when the window is used again (files changed in Explorer meanwhile).
        WM_ACTIVATE if (wparam & 0xffff) != 0 => {
            refresh_mods(hwnd);
            0
        }
        WM_CLOSE => {
            close_mods(hwnd);
            0
        }
        WM_DESTROY => {
            MODS_WINDOW.store(0, std::sync::atomic::Ordering::Relaxed);
            0
        }
        // SAFETY: default handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---------------------------------------------------------------- AmericasM's servers

/// What the servers window shows.
struct Servers {
    all: Vec<americasm::Server>,
    /// When `all` was read; `None` before the first list and after a try that failed.
    read_at: Option<std::time::Instant>,
    trouble: Option<americasm::Trouble>,
    loading: bool,
    /// The lines of the window's list, in its order (none while it shows a message).
    shown: Vec<americasm::Server>,
}

static SERVERS: Mutex<Servers> = Mutex::new(Servers { all: Vec::new(), read_at: None, trouble: None, loading: false, shown: Vec::new() });
/// The open servers window (0: none).
static SERVERS_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Posted to it when the list has been read, or could not be.
const WM_SERVERS_READ: u32 = WM_APP + 1;
/// Its client size, in 96-dpi units.
const SERVERS_SIZE: (i32, i32) = (680, 482);
/// A list younger than this is shown again as it is when the window opens.
const SERVERS_FRESH: std::time::Duration = std::time::Duration::from_secs(60);

fn servers() -> std::sync::MutexGuard<'static, Servers> {
    SERVERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Serveurs AmericasM: the public servers, read when the window opens and by Actualiser only.
fn open_servers(owner: HWND) {
    let open = SERVERS_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
    if open != 0 {
        // SAFETY: our own window.
        unsafe { SetForegroundWindow(open as HWND) };
    } else {
        owned_window(owner, "VtaViServers", servers_wndproc, "Serveurs AmericasM", SERVERS_SIZE);
    }
}

/// Reads the list again on a thread of its own, unless one is being read.
fn read_servers(hwnd: HWND) {
    let start = !std::mem::replace(&mut servers().loading, true);
    if start {
        std::thread::spawn(|| {
            let answer = americasm::fetch();
            let mut s = servers();
            s.loading = false;
            s.trouble = answer.as_ref().err().copied();
            s.read_at = answer.is_ok().then(std::time::Instant::now);
            s.all = answer.unwrap_or_default();
            drop(s);
            // The window open now, if any: the one that asked may be closed.
            let hwnd = SERVERS_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
            // SAFETY: a message without pointers; a window gone meanwhile just does not get it.
            unsafe { PostMessageW(hwnd as HWND, WM_SERVERS_READ, 0, 0) };
        });
    }
    show_servers(hwnd);
}

/// The servers that match the search, or why there is none, with the one picked before still picked.
fn show_servers(hwnd: HWND) {
    let picked = selected_server(hwnd).map(|s| s.id);
    let mut search = [0u16; 128];
    // SAFETY: the buffer's length given.
    let len = unsafe { GetWindowTextW(GetDlgItem(hwnd, ID_V_SEARCH), search.as_mut_ptr(), search.len() as i32) };
    let search = String::from_utf16_lossy(&search[..len.max(0) as usize]);
    let mut s = servers();
    let shown: Vec<_> = if s.loading { Vec::new() } else { s.all.iter().filter(|v| v.matches(&search)).cloned().collect() };
    let lines = if !shown.is_empty() {
        shown.iter().map(americasm::Server::line).collect()
    } else {
        let why = match s.trouble {
            _ if s.loading => "Lecture de la liste des serveurs…",
            Some(americasm::Trouble::Offline) => "Pas de réponse d'americasm.tech : vérifie ta connexion, puis clique sur « Actualiser ».",
            Some(americasm::Trouble::Answer) => "americasm.tech n'a pas envoyé de liste lisible : réessaie plus tard.",
            None if s.all.is_empty() => "Aucun serveur ouvert pour l'instant.",
            None => "Aucun serveur ne correspond à la recherche.",
        };
        vec![why.to_owned()]
    };
    let at = picked.and_then(|id| shown.iter().position(|v| v.id == id));
    s.shown = shown;
    drop(s);
    fill_list(hwnd, ID_V_LIST, &lines);
    if let Some(at) = at {
        // SAFETY: a list box of our own window.
        unsafe { SendMessageW(GetDlgItem(hwnd, ID_V_LIST), LB_SETCURSEL, at, 0) };
    }
    describe_server(hwnd);
}

fn selected_server(hwnd: HWND) -> Option<americasm::Server> {
    // SAFETY: a list box of our own window.
    let sel = unsafe { SendMessageW(GetDlgItem(hwnd, ID_V_LIST), LB_GETCURSEL, 0, 0) };
    usize::try_from(sel).ok().and_then(|i| servers().shown.get(i).cloned())
}

/// Under the list: what the picked server says of itself, else how many there are.
fn describe_server(hwnd: HWND) {
    let text = match selected_server(hwnd) {
        Some(s) => {
            let about = if s.about.is_empty() { "Pas de description.".to_owned() } else { s.about };
            if s.tags.is_empty() { about } else { format!("{about}\n{}", s.tags.join(" · ")) }
        }
        None => {
            let s = servers();
            let players: u32 = s.shown.iter().map(|v| v.players).sum();
            match s.shown.len() {
                0 => String::new(),
                n => format!("Serveurs : {n} · Joueurs : {players}\nChoisis un serveur pour lire sa description."),
            }
        }
    };
    set_text(hwnd, ID_V_ABOUT, &text);
}

/// Télécharger AmericasM is there only while it is not installed.
fn show_americasm(hwnd: HWND) {
    let show = if americasm::installed() { SW_HIDE } else { SW_SHOWNA };
    // SAFETY: a button of our own window.
    unsafe { ShowWindow(GetDlgItem(hwnd, ID_V_GET), show) };
}

/// Opens AmericasM on the picked server: it starts the game by itself, with its own settings.
fn join_server(hwnd: HWND) {
    let Some(link) = selected_server(hwnd).and_then(|s| americasm::link(&s.id)) else {
        message(hwnd, "Choisis d'abord un serveur dans la liste.", false);
        return;
    };
    if !americasm::installed() {
        if ask(
            hwnd,
            "AmericasM n'est pas installé.\n\n\
             C'est lui qui lance le jeu et rejoint le serveur. Installe-le depuis son site, puis reviens \
             cliquer sur Rejoindre.\n\nOuvrir americasm.tech ?",
        ) {
            shell_open(hwnd, americasm::DOWNLOAD_PAGE, None);
        }
        return;
    }
    if saves::game_running() {
        message(hwnd, "Ferme le jeu avant de rejoindre un serveur : AmericasM lance le sien.", true);
        return;
    }
    // SAFETY: plain query on our own window.
    let owner = unsafe { GetWindow(hwnd, GW_OWNER) };
    if checked(owner, ID_CLOSEAPPS) && !close_apps(hwnd, checked(owner, ID_DISCORD)) {
        return;
    }
    if !shell_open(hwnd, &link, None) {
        message(hwnd, "AmericasM ne s'est pas lancé.", true);
        return;
    }
    close_servers(hwnd);
    // SAFETY: our own window; AmericasM takes over from here.
    unsafe { ShowWindow(owner, SW_MINIMIZE) };
}

fn close_servers(hwnd: HWND) {
    // SAFETY: our own windows; the owner is enabled again before this one goes, so it gets the focus.
    unsafe {
        let owner = GetWindow(hwnd, GW_OWNER);
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(owner, 1);
        DestroyWindow(hwnd);
        SetForegroundWindow(owner);
    }
}

unsafe extern "system" fn servers_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(r) = skin_message(hwnd, msg, wparam, lparam) {
        return r;
    }
    match msg {
        WM_CREATE => {
            SERVERS_WINDOW.store(hwnd as isize, std::sync::atomic::Ordering::Relaxed);
            let font = ui().font;
            let info = "AmericasM est un multijoueur pour GTA VI, installé à part. Rejoindre l'ouvre : il lance le jeu et se \
                        connecte tout seul, avec son propre émulateur et ses propres réglages, pas ceux de ce launcher.";
            let list = WS_BORDER | WS_VSCROLL | WS_TABSTOP | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32;
            // SAFETY: children of the window being made; the hint's text lives through its call.
            unsafe {
                let info = control(hwnd, "STATIC", info, SS_LEFT, (20, 16, 640, 58), ID_V_INFO, font);
                skin::register(info, hwnd, skin::Kind::Dim);
                let search = control(hwnd, "EDIT", "", WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32, (28, 86, 624, 20), ID_V_SEARCH, font);
                let hint = w("Rechercher un serveur (nom, tag, description)");
                SendMessageW(search, windows_sys::Win32::UI::Controls::EM_SETCUEBANNER, 1, hint.as_ptr() as LPARAM);
                SendMessageW(search, windows_sys::Win32::UI::Controls::EM_LIMITTEXT, 80, 0);
                control(hwnd, "LISTBOX", "", list, (24, 122, 632, 216), ID_V_LIST, font);
                // The servers' own words: an « & » in them is an « & ».
                let about = control(hwnd, "STATIC", "", SS_LEFT | SS_NOPREFIX, (20, 350, 640, 74), ID_V_ABOUT, font);
                skin::register(about, hwnd, skin::Kind::Dim);
                control(hwnd, "BUTTON", "Rejoindre", WS_TABSTOP | WS_GROUP, (16, 434, 140, 32), ID_V_JOIN, font);
                control(hwnd, "BUTTON", "Actualiser", WS_TABSTOP, (164, 434, 110, 32), ID_V_REFRESH, font);
                control(hwnd, "BUTTON", "Télécharger AmericasM", WS_TABSTOP, (282, 434, 180, 32), ID_V_GET, font);
                control(hwnd, "BUTTON", "Fermer", WS_TABSTOP, (564, 434, 100, 32), ID_V_CLOSE, font);
            }
            show_americasm(hwnd);
            let fresh = servers().read_at.is_some_and(|t| t.elapsed() < SERVERS_FRESH);
            if fresh { show_servers(hwnd) } else { read_servers(hwnd) }
            theme::apply(hwnd);
            skin::fade_in(hwnd);
            0
        }
        WM_SERVERS_READ => {
            show_servers(hwnd);
            0
        }
        WM_COMMAND => {
            let code = ((wparam >> 16) & 0xffff) as u32;
            match (wparam & 0xffff) as i32 {
                ID_V_SEARCH if code == EN_CHANGE => show_servers(hwnd),
                ID_V_LIST if code == LBN_SELCHANGE => describe_server(hwnd),
                ID_V_LIST if code == LBN_DBLCLK => join_server(hwnd),
                ID_V_JOIN => join_server(hwnd),
                ID_V_REFRESH => read_servers(hwnd),
                ID_V_GET => {
                    shell_open(hwnd, americasm::DOWNLOAD_PAGE, None);
                }
                // IDCANCEL: Échap.
                ID_V_CLOSE | IDCANCEL => close_servers(hwnd),
                _ => {}
            }
            0
        }
        // Used again: AmericasM may have been installed meanwhile.
        WM_ACTIVATE if (wparam & 0xffff) != 0 => {
            show_americasm(hwnd);
            // SAFETY: the field of our own window.
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(GetDlgItem(hwnd, ID_V_SEARCH)) };
            0
        }
        WM_CLOSE => {
            close_servers(hwnd);
            0
        }
        WM_DESTROY => {
            SERVERS_WINDOW.store(0, std::sync::atomic::Ordering::Relaxed);
            0
        }
        // SAFETY: default handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn build_window(hwnd: HWND) {
    let Ui { font, title_font, .. } = ui();
    let hw = HW.get().cloned().unwrap_or_default();
    let ini = read_ini();
    let rec = profiles::recommend(&hw);
    let tier = match ini_get(&ini, "tier") {
        Some("low") => Tier::Low,
        Some("mid") => Tier::Mid,
        Some("high") => Tier::High,
        _ => rec,
    };
    let series_s = ini_get(&ini, "console").map_or(true, |c| c != "x");
    let on = |k: &str| ini_get(&ini, k) == Some("1");
    let rec_name = match rec {
        Tier::Low => "Low end",
        Tier::Mid => "Mid end",
        Tier::High => "High end",
    };
    let pc = format!(
        "{} · {} Go VRAM · {} Go RAM · {} threads\nConseillé pour ce PC : {rec_name}",
        hw.gpu,
        hw.vram_mb.div_ceil(1024),
        hw.ram_mb.div_ceil(1024),
        hw.threads
    );
    let grp = BS_GROUPBOX as u32;
    let radio = BS_AUTORADIOBUTTON as u32 | WS_TABSTOP;
    let check = BS_AUTOCHECKBOX as u32 | WS_TABSTOP;
    // Every control is made at no size; `layout` puts them in place (and again on each resize).
    const R0: (i32, i32, i32, i32) = (0, 0, 0, 0);
    // SAFETY: children of the window being created.
    unsafe {
        control(hwnd, "STATIC", &shown_name(), 0x0D /* SS_OWNERDRAW */, R0, ID_TITLE, title_font);
        let pc = control(hwnd, "STATIC", &pc, SS_LEFT, R0, ID_PC, font);
        skin::register(pc, hwnd, skin::Kind::Dim);
        // Whether a pad is plugged in (`pads`), looked at again every two seconds.
        let pad = control(hwnd, "STATIC", &pads::line(&pads::seen()), SS_LEFT, R0, ID_PAD, font);
        skin::register(pad, hwnd, skin::Kind::Dim);
        SetTimer(hwnd, PAD_TIMER, 2000, None);
        // The picture, top right (`VTA VI.png` beside the launcher, else the built-in one).
        let s = ui().scale;
        let bg = skin::top_colour();
        if let Some((bitmap, icon, _, _)) = logo::load((140.0 * s) as i32, (117.0 * s) as i32, bg) {
            let pic = control(hwnd, "STATIC", "", SS_BITMAP, R0, ID_LOGO, font);
            SendMessageW(pic, STM_SETIMAGE, IMAGE_BITMAP as WPARAM, bitmap as LPARAM);
            if ini_get(&read_ini(), "logo") == Some("0") {
                ShowWindow(pic, SW_HIDE);
            }
            if !icon.is_null() {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, icon as LPARAM);
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, icon as LPARAM);
            }
        }

        control(hwnd, "BUTTON", "Console", grp, R0, ID_GRP_CONSOLE, font);
        control(hwnd, "BUTTON", "Xbox Series X", radio | WS_GROUP, R0, ID_SERIES_X, font);
        control(hwnd, "BUTTON", "Xbox Series S (plus rapide)", radio, R0, ID_SERIES_S, font);

        control(hwnd, "BUTTON", "Ma config", grp, R0, ID_GRP_TIER, font);
        control(hwnd, "BUTTON", "Low end", radio | WS_GROUP, R0, ID_LOW, font);
        control(hwnd, "BUTTON", "Mid end", radio, R0, ID_MID, font);
        control(hwnd, "BUTTON", "High end", radio, R0, ID_HIGH, font);

        control(hwnd, "BUTTON", "Frame generation", grp, R0, ID_GRP_FG, font);
        control(hwnd, "BUTTON", "Aucune", radio | WS_GROUP, R0, ID_FG_OFF, font);
        control(hwnd, "BUTTON", "Lossless x2", radio, R0, ID_FG_AMD, font);
        control(hwnd, "BUTTON", "FSR 3", radio, R0, ID_FG_FSR, font);
        control(hwnd, "BUTTON", "FSR3+LS x4", radio, R0, ID_FG_FSR_LS, font);
        control(hwnd, "BUTTON", "DLSS FG", radio, R0, ID_FG_NVIDIA, font);
        control(hwnd, "STATIC", "Multiplicateur FSR 3 :", SS_LEFT, R0, ID_FGX_LABEL, font);
        control(hwnd, "BUTTON", "X2", radio | WS_GROUP, R0, ID_FGX_2, font);
        control(hwnd, "BUTTON", "X3", radio, R0, ID_FGX_3, font);
        control(hwnd, "BUTTON", "X4", radio, R0, ID_FGX_4, font);
        control(hwnd, "BUTTON", "X6", radio, R0, ID_FGX_6, font);

        control(hwnd, "BUTTON", &fps_button_text(ini_get(&read_ini(), "fps")), WS_TABSTOP | WS_GROUP, R0, ID_FPS, font);

        control(hwnd, "BUTTON", "Options", grp, R0, ID_GRP_OPTIONS, font);
        control(hwnd, "BUTTON", "Préparer les shaders avant de jouer (~5 min)", check | WS_GROUP, R0, ID_PRELOAD, font);
        control(hwnd, "BUTTON", "Mode compatibilité (plus lent, si le jeu plante)", check, R0, ID_COMPAT, font);
        control(hwnd, "BUTTON", "Traçage des crashs (build diag)", check, R0, ID_DIAG, font);
        control(hwnd, "BUTTON", "Version optimisée Zen 3 (Ryzen 5000 et plus)", check, R0, ID_ZEN3, font);
        control(hwnd, "BUTTON", "Graphismes réduits (distance, herbe, reflets : + de fps)", check, R0, ID_LOWGFX, font);

        control(hwnd, "BUTTON", "Pipelines natifs xmem (expérimental : shaders manquants)", check, R0, ID_NATIVE, font);
        control(hwnd, "BUTTON", "Statut Discord « Joue à GTA VI » (avec le logo)", check, R0, ID_DISCORD, font);
        control(hwnd, "BUTTON", "Vibrations de la manette", check, R0, ID_RUMBLE, font);
        control(hwnd, "BUTTON", &pad_volume_text(pad_volume(ini_get(&read_ini(), "padvol"))), WS_TABSTOP, R0, ID_PAD_VOLUME, font);
        control(hwnd, "BUTTON", "Fermer les applis inutiles avant de jouer (RAM, VRAM)", check, R0, ID_CLOSEAPPS, font);
        control(hwnd, "BUTTON", "FSR 4 complet (historique gardé : plus net, traînées possibles)", check, R0, ID_FSR4_HISTORY, font);
        control(hwnd, "BUTTON", "Mod menu grp (Z-ROX) en jeu (F4)", check, R0, ID_MODMENU, font);
        control(hwnd, "BUTTON", "Mods…", WS_TABSTOP, R0, ID_MODS, font);
        control(hwnd, "BUTTON", "Ray tracing (reflets, ombres ; sans : + de VRAM libre)", check, R0, ID_RT, font);
        control(hwnd, "STATIC", "Thème :", SS_LEFT, R0, ID_THEME_LABEL, font);
        control(hwnd, "BUTTON", "Clair", BS_RADIOBUTTON as u32 | WS_TABSTOP | WS_GROUP, R0, ID_THEME_LIGHT, font);
        control(hwnd, "BUTTON", "Sombre", BS_RADIOBUTTON as u32 | WS_TABSTOP, R0, ID_THEME_DARK, font);
        control(hwnd, "BUTTON", &language_button_text(ini_get(&read_ini(), "lang")), WS_TABSTOP, R0, ID_LANG, font);

        let list = LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32 | WS_VSCROLL | WS_BORDER | WS_TABSTOP | WS_GROUP;
        control(hwnd, "BUTTON", "Saves", grp, R0, ID_GRP_SAVES, font);
        let current = control(hwnd, "STATIC", "", SS_LEFT, R0, ID_SAVE_CURRENT, font);
        skin::register(current, hwnd, skin::Kind::Dim);
        control(hwnd, "STATIC", "Fun saves (ajoutées, jamais modifiées)", SS_LEFT, R0, ID_FUN_LABEL, font);
        control(hwnd, "LISTBOX", "", list, R0, ID_SAVE_LIST, font);
        control(hwnd, "STATIC", "Vraie progression (Nouvelle partie, gardée)", SS_LEFT, R0, ID_PROGRESS_LABEL, font);
        control(hwnd, "LISTBOX", "", list, R0, ID_PROGRESS_LIST, font);
        control(hwnd, "BUTTON", "Ajouter une save…", WS_TABSTOP | WS_GROUP, R0, ID_SAVE_ADD, font);
        control(hwnd, "BUTTON", "Nouvelle partie", WS_TABSTOP, R0, ID_SAVE_NEW, font);
        control(hwnd, "BUTTON", "Charger", WS_TABSTOP, R0, ID_SAVE_USE, font);
        control(hwnd, "BUTTON", "Dossier", WS_TABSTOP, R0, ID_SAVE_OPEN, font);

        control(hwnd, "BUTTON", "Plein écran (F11)", WS_TABSTOP | WS_GROUP, R0, ID_FULLSCREEN, font);
        control(hwnd, "BUTTON", "JOUER", BS_DEFPUSHBUTTON as u32 | WS_TABSTOP, R0, ID_PLAY, font);
        control(hwnd, "BUTTON", "Quitter", WS_TABSTOP, R0, ID_QUIT, font);
        control(hwnd, "BUTTON", "EN LIGNE (SixM)", WS_TABSTOP, R0, ID_ONLINE, font);
        control(hwnd, "BUTTON", "Serveurs AmericasM", WS_TABSTOP, R0, ID_SERVERS, font);
    }
    sync_progress(hwnd);
    refresh_saves(hwnd);
    set_checked(hwnd, if series_s { ID_SERIES_S } else { ID_SERIES_X }, true);
    set_checked(
        hwnd,
        match tier {
            Tier::Low => ID_LOW,
            Tier::Mid => ID_MID,
            Tier::High => ID_HIGH,
        },
        true,
    );
    set_checked(hwnd, ID_PRELOAD, on("preload"));
    set_checked(hwnd, ID_COMPAT, on("compat"));
    set_checked(hwnd, ID_DIAG, on("diag"));
    set_checked(hwnd, ID_LOWGFX, on("lowgfx"));
    set_checked(hwnd, ID_NATIVE, on("native"));
    // Vibration: on unless turned off ("rumble=0").
    set_checked(hwnd, ID_RUMBLE, ini_get(&ini, "rumble") != Some("0"));
    // Closing the hungry apps: off unless turned on ("closeapps=1"); it asks before closing.
    set_checked(hwnd, ID_CLOSEAPPS, on("closeapps"));
    // The title's FSR 4 with its history: off unless turned on ("fsr4full=1").
    set_checked(hwnd, ID_FSR4_HISTORY, on("fsr4full"));
    // The grp menu started once in the world: off unless turned on ("modmenu=1").
    set_checked(hwnd, ID_MODMENU, on("modmenu"));
    // Ray tracing: on unless turned off ("rt=0"); off frees up to ~1.5 GB of the card (0.8.1, 19/12).
    // larp-more-better has no such switch: the box is greyed there.
    let rt_ok = !is_more_better(&paths(&ini).repo);
    set_checked(hwnd, ID_RT, !rt_ok || ini_get(&ini, "rt") != Some("0"));
    // SAFETY: a child of the window being made.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(GetDlgItem(hwnd, ID_RT), i32::from(rt_ok)) };
    // Discord: offered where VTA VI.ini has an Application ID (discord=...), on unless turned off.
    let discord_ok = ini_get(&ini, "discord").and_then(discord::client_id).is_some();
    set_checked(hwnd, ID_DISCORD, discord_ok && ini_get(&ini, "discordstatus") != Some("0"));
    // SAFETY: a child of the window being made.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(GetDlgItem(hwnd, ID_DISCORD), i32::from(discord_ok)) };
    // The Zen 3 build: offered where this CPU runs it, on unless turned off ("zen3=0").
    let zen3_ok = hw.cpu_zen3;
    set_checked(hwnd, ID_ZEN3, zen3_ok && ini_get(&ini, "zen3") != Some("0"));
    // SAFETY: a child of the window being made.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(GetDlgItem(hwnd, ID_ZEN3), i32::from(zen3_ok)) };
    let framegen = match ini_get(&ini, "framegen") {
        Some("amd") => FrameGen::Amd,
        Some("fsr") => FrameGen::AmdFsr,
        Some("fsrls") => FrameGen::AmdFsrLs,
        Some("nvidia") => FrameGen::Nvidia,
        Some("off") => FrameGen::Off,
        _ => profiles::framegen_for(&hw.gpu),
    };
    set_checked(
        hwnd,
        match framegen {
            FrameGen::Off => ID_FG_OFF,
            FrameGen::Amd => ID_FG_AMD,
            FrameGen::AmdFsr => ID_FG_FSR,
            FrameGen::AmdFsrLs => ID_FG_FSR_LS,
            FrameGen::Nvidia => ID_FG_NVIDIA,
        },
        true,
    );
    // FSR 3's multiplier ("fgx=2", 3, 4 or 6; X2 unless set).
    // X3 to X6 are larp's MVFG: not offered where the build has none (VODKA).
    let mvfg_most = larp_mvfg_most(&paths(&ini).repo);
    let fgx = match ini_get(&ini, "fgx") {
        Some("3") if mvfg_most >= 3 => ID_FGX_3,
        Some("4") if mvfg_most >= 4 => ID_FGX_4,
        Some("6") if mvfg_most >= 6 => ID_FGX_6,
        _ => ID_FGX_2,
    };
    set_checked(hwnd, fgx, true);
    for (id, x) in [(ID_FGX_3, 3), (ID_FGX_4, 4), (ID_FGX_6, 6)] {
        // SAFETY: a child of the window being made.
        unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(GetDlgItem(hwnd, id), i32::from(mvfg_most >= x)) };
    }
    set_checked(hwnd, ID_THEME_LIGHT, !theme::dark());
    set_checked(hwnd, ID_THEME_DARK, theme::dark());
    layout(hwnd);
}

// ---------------------------------------------------------------- layout

/// The settings column, in 96-dpi units from its top left: (control, x, y, width, height).
const LEFT: &[(i32, i32, i32, i32, i32)] = &[
    (ID_TITLE, 0, 0, 270, 40),
    (ID_PC, 0, 44, 276, 60),
    (ID_PAD, 0, 106, 278, 22),
    (ID_LOGO, 280, -6, 140, 117),
    (ID_GRP_CONSOLE, 0, 136, 420, 72),
    (ID_SERIES_X, 16, 168, 190, 28),
    (ID_SERIES_S, 214, 168, 190, 28),
    (ID_GRP_TIER, 0, 216, 420, 72),
    (ID_LOW, 16, 248, 124, 28),
    (ID_MID, 148, 248, 124, 28),
    (ID_HIGH, 280, 248, 124, 28),
    (ID_GRP_FG, 0, 296, 420, 108),
    (ID_FPS, 244, 300, 160, 26),
    (ID_FG_OFF, 16, 328, 66, 28),
    (ID_FG_AMD, 86, 328, 86, 28),
    (ID_FG_FSR, 176, 328, 60, 28),
    (ID_FG_FSR_LS, 240, 328, 94, 28),
    (ID_FG_NVIDIA, 338, 328, 66, 28),
    (ID_FGX_LABEL, 18, 368, 140, 20),
    (ID_FGX_2, 164, 364, 56, 28),
    (ID_FGX_3, 224, 364, 56, 28),
    (ID_FGX_4, 284, 364, 56, 28),
    (ID_FGX_6, 344, 364, 60, 28),
    (ID_GRP_OPTIONS, 0, 412, 420, 356),
    (ID_PRELOAD, 14, 444, 392, 26),
    (ID_COMPAT, 14, 470, 392, 26),
    (ID_DIAG, 14, 496, 392, 26),
    (ID_ZEN3, 14, 522, 392, 26),
    (ID_LOWGFX, 14, 548, 392, 26),
    (ID_NATIVE, 14, 574, 392, 26),
    (ID_DISCORD, 14, 600, 392, 26),
    (ID_RUMBLE, 14, 626, 214, 26),
    (ID_PAD_VOLUME, 236, 625, 170, 28),
    (ID_CLOSEAPPS, 14, 652, 392, 26),
    (ID_FSR4_HISTORY, 14, 678, 392, 26),
    (ID_MODMENU, 14, 704, 280, 26),
    (ID_MODS, 300, 702, 106, 30),
    (ID_RT, 14, 730, 392, 26),
    (ID_THEME_LABEL, 4, 786, 60, 20),
    (ID_THEME_LIGHT, 68, 782, 90, 28),
    (ID_THEME_DARK, 164, 782, 90, 28),
    (ID_LANG, 264, 782, 156, 28),
];
const LEFT_W: i32 = 420;
const LEFT_H: i32 = 814;
/// From this client width (96-dpi units) the saves sit beside the settings instead of under them.
const WIDE: i32 = 900;
/// The narrow window: the settings, then the saves (at least this tall), then the bottom row.
const NARROW_W: i32 = 460;
const NARROW_SAVES_Y: i32 = 834;
const NARROW_SAVES_MIN: i32 = 220;
const NARROW_H: i32 = NARROW_SAVES_Y + NARROW_SAVES_MIN + 60 + ONLINE_ROW;
/// The narrow window's row for EN LIGNE and the servers, between the saves and the bottom row.
const ONLINE_ROW: i32 = 44;
/// The wide window's first size, and the smallest client size of any window.
const WIDE_START: (i32, i32) = (1100, 840);
const MIN_CLIENT: (i32, i32) = (NARROW_W, LEFT_H + 64);

/// Places every control for the window's client size: one column when narrow, the saves on the
/// right of the settings when wide (maximized, full screen), the whole centered on big screens.
fn layout(hwnd: HWND) {
    let s = ui().scale;
    // SAFETY: our own window.
    let rc = unsafe {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        rc
    };
    let (cw, ch) = ((rc.right as f32 / s) as i32, (rc.bottom as f32 / s) as i32);
    if cw <= 0 || ch <= 0 {
        return;
    }
    let px = |v: i32| (v as f32 * s).round() as i32;
    // SAFETY: children of our own window (a missing one is a null handle, which MoveWindow refuses).
    let put = |id: i32, x: i32, y: i32, wd: i32, ht: i32| unsafe {
        MoveWindow(GetDlgItem(hwnd, id), px(x), px(y), px(wd.max(0)), px(ht.max(0)), 0);
    };
    // The settings' top left, the saves box, and the bottom row's right end and top.
    let (lx, ly, sx, sy, sw, sh, right, by) = if cw >= WIDE {
        let bw = (cw - 40).min(1280);
        let bh = (ch - 24).clamp(LEFT_H + 40, 960);
        let (x0, y0) = ((cw - bw) / 2, ((ch - bh) / 2).max(12));
        let sx = x0 + LEFT_W + 24;
        (x0, y0, sx, y0, x0 + bw - sx, bh - 50, x0 + bw, y0 + bh - 36)
    } else {
        let sh = (ch - 60 - ONLINE_ROW - NARROW_SAVES_Y).max(NARROW_SAVES_MIN);
        (20, 12, 20, NARROW_SAVES_Y, LEFT_W, sh, 20 + LEFT_W, NARROW_SAVES_Y + sh + 12 + ONLINE_ROW)
    };
    for &(id, x, y, wd, ht) in LEFT {
        put(id, lx + x, ly + y, wd, ht);
    }

    put(ID_GRP_SAVES, sx, sy, sw, sh);
    let (ix, iw) = (sx + 16, sw - 32);
    put(ID_SAVE_CURRENT, ix, sy + 32, iw, 20);
    let button_y = sy + sh - 46;
    let mut x = ix;
    for (id, wd) in [(ID_SAVE_ADD, 132), (ID_SAVE_NEW, 120), (ID_SAVE_USE, 90), (ID_SAVE_OPEN, 84)] {
        put(id, x, button_y, wd, 32);
        x += wd + 8;
    }
    let (top, bottom) = (sy + 60, button_y - 14);
    if sw >= 640 {
        // Side by side.
        let col = (iw - 16) / 2;
        put(ID_FUN_LABEL, ix, top, col, 20);
        put(ID_SAVE_LIST, ix, top + 28, col, bottom - top - 28);
        put(ID_PROGRESS_LABEL, ix + col + 16, top, col, 20);
        put(ID_PROGRESS_LIST, ix + col + 16, top + 28, col, bottom - top - 28);
    } else {
        // One above the other.
        let half = (bottom - top - 6) / 2;
        put(ID_FUN_LABEL, ix, top, iw, 20);
        put(ID_SAVE_LIST, ix, top + 28, iw, half - 28);
        put(ID_PROGRESS_LABEL, ix, top + half + 6, iw, 20);
        put(ID_PROGRESS_LIST, ix, top + half + 34, iw, half - 28);
    }

    put(ID_QUIT, right - 104, by, 104, 36);
    put(ID_PLAY, right - 260, by - 6, 144, 46);
    put(ID_FULLSCREEN, right - 420, by, 148, 36);
    if cw >= WIDE {
        put(ID_ONLINE, right - 740, by, 152, 36);
        put(ID_SERVERS, right - 580, by, 152, 36);
    } else {
        put(ID_ONLINE, right - LEFT_W, by - ONLINE_ROW, 206, 36);
        put(ID_SERVERS, right - 206, by - ONLINE_ROW, 206, 36);
    }
    // SAFETY: our own window.
    unsafe {
        RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
    }
}

fn is_full() -> bool {
    FULL.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Full screen (borderless, the whole monitor) on and off: F11, Échap to leave, or the button.
fn toggle_full(hwnd: HWND) {
    let mut full = FULL.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: our own window; the structs are sized before the calls that fill them.
    unsafe {
        if let Some((style, place)) = full.take() {
            drop(full);
            SetWindowLongPtrW(hwnd, GWL_STYLE, style);
            SetWindowPlacement(hwnd, &place);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
            set_text(hwnd, ID_FULLSCREEN, "Plein écran (F11)");
        } else {
            let mut place: WINDOWPLACEMENT = std::mem::zeroed();
            place.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetWindowPlacement(hwnd, &mut place) == 0
                || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) == 0
            {
                return;
            }
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            *full = Some((style, place));
            drop(full);
            SetWindowLongPtrW(hwnd, GWL_STYLE, (style & !(WS_OVERLAPPEDWINDOW | WS_MAXIMIZE) as isize) | WS_POPUP as isize);
            let r = mi.rcMonitor;
            SetWindowPos(hwnd, HWND_TOP, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
            set_text(hwnd, ID_FULLSCREEN, "Fenêtre (F11)");
        }
    }
}

/// How the window was left, for the next start (`window=` in the ini).
fn window_state(hwnd: HWND) -> &'static str {
    if is_full() {
        "full"
    // SAFETY: our own window.
    } else if unsafe { IsZoomed(hwnd) } != 0 {
        "max"
    } else {
        "normal"
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(r) = skin_message(hwnd, msg, wparam, lparam) {
        return r;
    }
    match msg {
        WM_CREATE => {
            build_window(hwnd);
            theme::apply(hwnd);
            0
        }
        WM_SIZE => {
            layout(hwnd);
            0
        }
        WM_GETMINMAXINFO => {
            if UI.get().is_some() {
                let s = ui().scale;
                let mut r = RECT {
                    left: 0,
                    top: 0,
                    right: (MIN_CLIENT.0 as f32 * s) as i32,
                    bottom: (MIN_CLIENT.1 as f32 * s) as i32,
                };
                // SAFETY: the MINMAXINFO the message hands us; our own window's style.
                unsafe {
                    AdjustWindowRectEx(&mut r, GetWindowLongW(hwnd, GWL_STYLE) as u32, 0, 0);
                    (*(lparam as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: r.right - r.left, y: r.bottom - r.top };
                }
            }
            0
        }
        WM_TIMER if wparam == PAD_TIMER => {
            set_text(hwnd, ID_PAD, &pads::line(&pads::seen()));
            0
        }
        WM_COMMAND => {
            let code = ((wparam >> 16) & 0xffff) as u32;
            // BN_CLICKED: a switch or a choice of ours changes first.
            if code == 0 && lparam != 0 {
                skin::clicked(lparam as HWND);
            }
            match (wparam & 0xffff) as i32 {
                ID_PLAY => play(hwnd),
                ID_ONLINE => play_online(hwnd),
                ID_SERVERS => open_servers(hwnd),
                ID_SAVE_ADD => add_save(hwnd),
                ID_SAVE_NEW => new_game(hwnd),
                ID_SAVE_USE => use_save(hwnd),
                ID_SAVE_OPEN => open_saves_folder(),
                ID_FULLSCREEN => toggle_full(hwnd),
                ID_MODS => open_mods(hwnd),
                ID_LANG => pick_language(hwnd),
                ID_FPS => pick_fps(hwnd),
                ID_PAD_VOLUME => pick_pad_volume(hwnd),
                ID_THEME_LIGHT => choose_theme(hwnd, false),
                ID_THEME_DARK => choose_theme(hwnd, true),
                ID_SAVE_LIST | ID_PROGRESS_LIST if code == LBN_DBLCLK => use_save(hwnd),
                // One list picked at a time.
                id @ (ID_SAVE_LIST | ID_PROGRESS_LIST) if code == LBN_SELCHANGE => {
                    let other = if id == ID_SAVE_LIST { ID_PROGRESS_LIST } else { ID_SAVE_LIST };
                    // SAFETY: a list box of our own window.
                    unsafe { SendMessageW(GetDlgItem(hwnd, other), LB_SETCURSEL, usize::MAX, 0) };
                }
                // SAFETY: our own window.
                ID_QUIT => unsafe {
                    DestroyWindow(hwnd);
                },
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            set_ini_key("window", window_state(hwnd));
            // The run that just ended (the launcher stays until the game closes when Discord,
            // Lossless or the mod menu runs): its progress into its real-progress save.
            sync_progress(std::ptr::null_mut());
            // SAFETY: plain call.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: default handling.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn main() {
    darner_home(&paths(&read_ini()).repo);
    theme::init(ini_get(&read_ini(), "theme"));
    skin::set_sonic(ini_get(&read_ini(), "sonic") == Some("1"));
    // SAFETY: process setup and the message loop of our one window.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let dpi = GetDpiForSystem().max(96);
        let scale = dpi as f32 / 96.0;
        let face = w("Segoe UI");
        let mk = |pt: i32, weight: u32| {
            CreateFontW(-(pt * dpi as i32 / 72), 0, 0, 0, weight as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, face.as_ptr())
        };
        let font = mk(10, FW_NORMAL);
        let title = mk(20, FW_BOLD);
        let _ = UI.set((font as isize, title as isize, (scale * 1000.0) as u32));
        skin::init(dpi);
        let _ = HW.set(hardware());

        let inst = GetModuleHandleW(std::ptr::null());
        let class = w("VtaViLauncher");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszClassName: class.as_ptr(),
            hIcon: LoadIconW(std::ptr::null_mut(), IDI_APPLICATION),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);

        // The first size: one column when it fits the screen's work area, else the wide layout.
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let mut work: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
        let frame = |cw: i32, ch: i32| {
            let mut r = RECT { left: 0, top: 0, right: (cw as f32 * scale) as i32, bottom: (ch as f32 * scale) as i32 };
            AdjustWindowRectEx(&mut r, style, 0, 0);
            (r.right - r.left, r.bottom - r.top)
        };
        let (work_w, work_h) = (work.right - work.left, work.bottom - work.top);
        let narrow = frame(NARROW_W, NARROW_H);
        let (ww, wh) = if narrow.1 <= work_h {
            // As tall as the screen lets the save lists be, up to 400.
            let tall = frame(NARROW_W, NARROW_SAVES_Y + 400 + 60);
            (tall.0, tall.1.min(work_h))
        } else {
            let (w0, h0) = frame(WIDE_START.0, WIDE_START.1);
            (w0.min(work_w), h0.min(work_h))
        };
        let title_text = w(&shown_name());
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title_text.as_ptr(),
            style,
            work.left + (work_w - ww).max(0) / 2,
            work.top + (work_h - wh).max(0) / 2,
            ww,
            wh,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        skin::fade_in(hwnd);
        // As it was left: maximized, full screen, or a plain window.
        match ini_get(&read_ini(), "window") {
            Some("max") => {
                ShowWindow(hwnd, SW_SHOWMAXIMIZED);
            }
            Some("full") => {
                ShowWindow(hwnd, SW_SHOWNORMAL);
                toggle_full(hwnd);
            }
            _ => {
                ShowWindow(hwnd, SW_SHOWNORMAL);
            }
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            // F11 (and Échap in full screen) wherever the focus is.
            if msg.message == WM_KEYDOWN && (msg.wParam == VK_F11 as WPARAM || (msg.wParam == VK_ESCAPE as WPARAM && is_full())) {
                toggle_full(hwnd);
                continue;
            }
            // F8 (secret): the VI picture hidden or shown again, kept in the ini.
            if msg.message == WM_KEYDOWN && msg.wParam == VK_F8 as WPARAM {
                toggle_logo(hwnd);
                continue;
            }
            // F4 (secret): the Sonic look, or back.
            if msg.message == WM_KEYDOWN && msg.wParam == VK_F4 as WPARAM {
                toggle_sonic(hwnd);
                continue;
            }
            // The servers window: Tab between its search, list and buttons, Échap closes it.
            let servers = SERVERS_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
            if servers != 0 && IsDialogMessageW(servers as HWND, &msg) != 0 {
                continue;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_language_choice() {
        assert_eq!(language_switch(None), None);
        assert_eq!(language_switch(Some("auto")), None);
        assert_eq!(language_switch(Some("xx-YY")), None);
        assert_eq!(language_switch(Some("es-MX")).as_deref(), Some("LARP_GAME_LANGUAGE=es-MX"));
        assert_eq!(language_switch(Some(" en-us ")).as_deref(), Some("LARP_GAME_LANGUAGE=en-US"));
        assert_eq!(language_button_text(Some("fr-FR")), "Langue : Français");
        assert_eq!(language_button_text(Some("nope")), "Langue : Auto");
        // Every code is one the game lists in its MicrosoftGame.Config (seen on this build).
        let listed = "en-US fr-FR de-DE it-IT es-ES es-MX pt-BR pt-PT pl-PL ru-RU ko-KR zh-TW";
        assert!(LANGUAGES[1..].iter().all(|(c, _, _)| listed.split(' ').any(|l| l == *c)));
    }

    #[test]
    fn a_build_with_its_own_home_never_shares_progress() {
        let ini = |home: &str| vec![("home".to_owned(), home.to_owned())];
        let game = Path::new(r"E:\g\game.exe");
        assert_eq!(share_of(&ini(r"E:\old\home"), game), PathBuf::from(r"E:\old\home\Saves"));
        assert_eq!(share_of(&ini(" "), game), PathBuf::from(r"E:\g\Saves"));
        assert_eq!(share_of(&[], game), PathBuf::from(r"E:\g\Saves"));
    }

    #[test]
    fn the_controllers_switches_reach_the_emulator() {
        let env = |rumble, volume| pad_env(rumble, volume).into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>();
        assert!(env(true, 100).is_empty());
        assert_eq!(env(false, 100), ["LARP_RUMBLE=0"]);
        assert_eq!(env(true, 50), ["LARP_DS_SPEAKER_GAIN_DB=-6.0"]);
        assert_eq!(env(true, 1), ["LARP_DS_SPEAKER_GAIN_DB=-24.0"]);
        assert_eq!(env(false, 0), ["LARP_RUMBLE=0", "LARP_DS_SPEAKER=0"]);
        assert_eq!([None, Some(""), Some("101"), Some("-1"), Some(" 30 "), Some("0")].map(pad_volume), [100, 100, 100, 100, 30, 0]);
        assert_eq!((pad_volume_text(0), pad_volume_text(30)), ("Son manette : coupé".into(), "Son manette : 30 %".into()));
    }

    #[test]
    fn fps_caps_are_read_and_named() {
        assert_eq!(fps_button_text(None), "Limite fps : jeu");
        assert_eq!(fps_button_text(Some("")), "Limite fps : jeu");
        assert_eq!(fps_button_text(Some("1000")), "Limite fps : aucune");
        assert_eq!(fps_button_text(Some(" 60 ")), "Limite fps : 60");
        assert_eq!(fps_button_text(Some("75")), "Limite fps : 75");
        assert_eq!((fps_cap(Some("0")), fps_cap(Some("1001")), fps_cap(Some("x"))), (None, None, None));
        assert!(FPS_CAPS[1..].iter().all(|(v, _, _)| fps_cap(Some(v)).is_some()));
    }

    /// larp-more-better gets the shared saves through junctions and keeps its other files apart; a
    /// folder of its own with files in it is never replaced.
    #[test]
    fn more_better_shares_the_saves_only() {
        assert_eq!((playtime_name("VTA more better"), playtime_name("VTA VI larp")), ("VTA VI skuza", "VTA VI larp"));
        assert!(is_launcher_name("VTA more better") && is_launcher_name("VTA VI skuza") && !is_launcher_name("vta-vi"));
        let dir = std::env::temp_dir().join(format!("vta-more-better-test-{}", std::process::id()));
        let shared = dir.join("data");
        let saves = shared.join("7952987A").join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("a"), b"1").unwrap();
        std::fs::write(shared.join("7952987A").join("settings.ini"), b"x").unwrap();
        let own = more_better_data(&shared).unwrap().join("7952987A");
        assert_eq!(std::fs::read(own.join("saves").join("a")).unwrap(), b"1");
        assert!(!own.join("settings.ini").exists());
        std::fs::write(own.join("saves").join("b"), b"2").unwrap();
        assert_eq!(std::fs::read(saves.join("b")).unwrap(), b"2");
        assert!(more_better_data(&shared).is_ok());
        std::fs::remove_dir(own.join("storage")).unwrap();
        std::fs::create_dir(own.join("storage")).unwrap();
        std::fs::write(own.join("storage").join("c"), b"3").unwrap();
        assert!(more_better_data(&shared).is_err() && own.join("storage").join("c").is_file());
        std::fs::remove_dir(own.join("saves")).unwrap();
        assert!(saves.join("a").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The folder VTA VI's setup installs (`vodka\bin\vodka.exe`, `BUILD.txt` with `mvfg=6`) is a
    /// VODKA package run from `bin\`, with MVFG up to 6x.
    #[test]
    fn knows_the_setups_vodka_package() {
        let dir = std::env::temp_dir().join(format!("vta-vodka-package-test-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("vodka.exe"), b"").unwrap();
        assert!(is_vodka(&dir) && is_larp(&dir) && is_package(&dir) && !larp_package(&dir));
        assert_eq!(emulator_exe(&dir), "vodka.exe");
        assert_eq!(larp_mvfg_most(&dir), 2);
        std::fs::write(dir.join("BUILD.txt"), "vodka 0.7.0\r\nmvfg=6\r\n").unwrap();
        assert_eq!(larp_mvfg_most(&dir), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The messages `skin` answers for every window: their painting, their labels' and lists' colours,
/// the owner-drawn controls.
fn skin_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_PAINT => {
            skin::paint_window(hwnd);
            Some(0)
        }
        WM_ERASEBKGND => Some(1),
        WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT => Some(skin::ctl_color(msg, wparam as HDC, lparam as HWND)),
        WM_DRAWITEM => {
            skin::draw_item(lparam);
            Some(1)
        }
        WM_MEASUREITEM => {
            skin::measure_item(lparam);
            Some(1)
        }
        _ => None,
    }
}
