//! What each launcher choice turns into on `victory.exe play`. Pure: tested without a window.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Console {
    SeriesX,
    SeriesS,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tier {
    Low,
    Mid,
    High,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Choice {
    pub console: Console,
    pub tier: Tier,
    /// `--preload`: every shader and the recorded pipelines made before the game starts.
    pub preload: bool,
    /// `VICTORY_THIN=0`, `VICTORY_JOIN_PARTS=1`: list translation on the title's own threads.
    /// Costs CPU time (it is the slow side on a 12-thread CPU); only for a run that misbehaves.
    pub compat: bool,
    /// The diagnostics build with `VICTORY_D3D12_DRED=light`: breadcrumbs and the faulting
    /// address, so a lost device names the list and command it stopped in. On the RX 6650 XT
    /// the one run with it (2026-11-30 17:27) went past frame 8000; the runs without it, or with
    /// `faults` only (no page fault was recorded), lost the device near frame 4000.
    pub diag: bool,
    /// Frame generation: none, AMD (Lossless Scaling x2 put on the game's window by the launcher:
    /// the fork's own FSR 3 frame generation needs DLSS, so an RTX card), or NVIDIA (DLSS Frame
    /// Generation x2 in the layer, RTX 40 or later; FSR 3 on RTX 20/30 through `--fg-type auto`).
    pub framegen: FrameGen,
    /// A card of 8 GB or less: Mid takes less of it ([`switches`]).
    pub small_card: bool,
    /// FSR 3's multiplier: 2, FidelityFX's frame generation; 3, 4 or 6, VIctory's own (`VICTORY_WARP_X`,
    /// the made frames moved along the title's motion vectors), from the same inputs.
    pub fgx: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FrameGen {
    #[default]
    Off,
    Amd,
    /// Experimental: VIctory's FSR 3 frame generation without DLSS (`VICTORY_FSR_WITHOUT_DLSS=1`), over
    /// the title's own FidelityFX upscaling; the fork turns it off for a stop of the title
    /// (+0x2219650, its fatal-error path) seen with it.
    AmdFsr,
    /// FSR 3 x2 in the layer, then Lossless Scaling x2 on the window: four frames shown for
    /// each one rendered (FidelityFX frame generation makes one frame between two, never more).
    AmdFsrLs,
    Nvidia,
}

/// The frame generation a card gets by default: NVIDIA's for a GeForce, AMD's (Lossless
/// Scaling) for a Radeon, none for anything else.
pub fn framegen_for(gpu: &str) -> FrameGen {
    let g = gpu.to_ascii_lowercase();
    if g.contains("nvidia") || g.contains("geforce") {
        FrameGen::Nvidia
    } else if g.contains("amd") || g.contains("radeon") {
        FrameGen::Amd
    } else {
        FrameGen::Off
    }
}

/// What the PC has, for the recommended tier.
#[derive(Clone, Debug, Default)]
pub struct Hardware {
    pub gpu: String,
    pub vram_mb: u64,
    pub ram_mb: u64,
    pub threads: usize,
    /// An AMD CPU of family 19h or later (Zen 3, 4, 5): it runs a `target-cpu=znver3` build.
    pub cpu_zen3: bool,
}

/// 8 GB of card memory or 16 GB of RAM or less: Low. 16 GB of card and 32 GB of RAM or more:
/// High. Between: Mid. Unknown card memory (0) counts as Low.
pub fn recommend(hw: &Hardware) -> Tier {
    let ram_gb = hw.ram_mb.div_ceil(1024);
    let vram_gb = hw.vram_mb.div_ceil(1024);
    if vram_gb <= 8 || ram_gb <= 16 {
        Tier::Low
    } else if vram_gb >= 16 && ram_gb >= 32 {
        Tier::High
    } else {
        Tier::Mid
    }
}

/// The arguments after `victory.exe`, game executable included.
pub fn play_args(choice: &Choice, game_exe: &str) -> Vec<String> {
    let mut a: Vec<String> = vec!["play".into(), game_exe.into(), "--no-framegen-ready".into()];
    let mut push = |s: &[&str]| a.extend(s.iter().map(|s| (*s).to_owned()));
    match choice.console {
        Console::SeriesS => push(&["--series-s"]),
        // Series X on Low/Mid: scene at 1080p upscaled by the title (16 ms less card time than
        // the stock 4K output on the 7900XTX fork's measurements); High: native 1440p.
        Console::SeriesX => push(&["--res", if choice.tier == Tier::High { "1440" } else { "1080to1440" }]),
    }
    // NVIDIA's frame generation runs only on top of DLSS (`play` turns it on with DLSS alone).
    let nvidia = choice.framegen == FrameGen::Nvidia;
    let (dlss, fps) = match choice.tier {
        // AMD cards and 8 GB cards: no DLSS (needs NVIDIA's files and room on the card).
        Tier::Low => (if nvidia { "quality" } else { "off" }, "30"),
        // DLSS is used only where `play` finds NVIDIA's files; elsewhere the title upscales.
        Tier::Mid => ("quality", "60"),
        Tier::High => ("quality", "1000"),
    };
    push(&["--dlss", dlss, "--fps", fps]);
    if nvidia {
        // Two frames shown for each one rendered; `auto`: DLSS Frame Generation on an RTX 40 or
        // later, FSR 3 on other RTX cards (both on top of DLSS).
        push(&["--framegen", "2", "--fg-type", "auto"]);
    }
    if choice.preload {
        push(&["--preload"]);
    }
    for s in switches(choice) {
        a.push("--set".into());
        a.push(s);
    }
    a
}

/// The `VICTORY_...=value` switches of a choice (all MB unless said otherwise; every name is read
/// by VIctory-NVIDIA with this meaning).
pub fn switches(choice: &Choice) -> Vec<String> {
    let mut s: Vec<&str> = Vec::new();
    match choice.tier {
        // 7900XTX fork's "-Low" for a card of 8 GB or less, with the texture budget at 1536:
        // at 2560 the RX 6650 XT ran 900 MB past its budget before losing the device (run of
        // 2026-11-30 17:12). Its thread cuts are left out: the frame waits on the CPU side.
        Tier::Low => s.extend([
            // The whole card budget the layer sizes itself from (texture line, card copies, room
            // kept for render targets). Every device loss on the RX 6650 XT came with the card
            // 300-900 MB past the system's ~6.3 GB budget (last: 7223 of 6514 MB at frame 10242),
            // the texture budget alone did not stop it. At 5120 the card still held ~6.9 GB (the
            // title's own targets and heaps are not sized from it) and only the textures were
            // starved: 28,000-31,000 waiting, roads and houses drawn black (run of 2026-12-01
            // 14:59). 6144: room for textures again, ~400 MB under where the device losses were.
            // 6144 (with textures at 2560) let the textures fill the card: 7.9 GB in use, the GPU
            // waiting 120-300 ms a frame, 3-5 fps (runs of 2026-12-01 16:18 and 16:25). Back to
            // the 10 fps run of 14:59: 5120 with textures at 2048 (roads may stay black).
            "VICTORY_VRAM_BUDGET_MB=5120",
            // Renderer port #1: the title's 174 MB constants heap read by the card where the
            // title writes it, instead of a card copy kept in step. The RX 6650 XT spent 52 ms a
            // frame sending 122 MB up and 18 ms fetching 22 MB back in the world (run of
            // 2026-11-30 19:02, 8.3 fps); the 7900XTX fork measured ports 1+2 at 57-75 -> 53 ms.
            // Off by default in VIctory-NVIDIA (F1: CONSTANTS HEAP IN PLACE).
            "VICTORY_PORT_CONSTANTS=1",
            // (Not VICTORY_PORT_CBV=1, renderer port #5 ported from the 7900XTX fork: it read
            // ~2,000 tables' constant buffers a frame in place, but the run of 20:32 had many
            // wrong shader results on screen and 8.8 fps against 9.5 without it. Not confirmed
            // why; the likely cause: the card reads constants the title may already be rewriting
            // for a later frame, this base preparing submissions ahead (THIN, ASYNC_SUBMIT).)
            // (Not VICTORY_PORT_DESCRIPTORS=1, renderer port #2 ported from the 7900XTX fork: on
            // this base it patched the six stores, but the fallback still found ~11 view records
            // a frame that no store told of, on the 16 of the heap's pages it looks at, the
            // title's memcpy into the heap marked none, and the run of 20:01 had missing
            // geometry, 579 draws dropped a frame and 6.7 fps against 9.5 without it.)
            // 1536 left ~20,000 textures waiting for room (drawn black) in the run of 19:35;
            // the constants port gave back its 174 MB card copy; 2048 under a 5120 cap still
            // left them waiting; 2560 too (32,000 waiting, the road black, run of 2026-12-01
            // 15:45): with this switch set, `resource::room` refuses textures once their copies
            // hold that much, whatever the card has. 3584 tried (run of 15:52): the card went
            // past its memory and was paged into the PC's, 110-216 ms a frame on the GPU and
            // 2-3 fps against 10. Back to 2560: an 8 GB card has no more room for them here.
            "VICTORY_TEXTURE_BUDGET_MB=2048",
            // Texture levels take card memory only once a shader reads them (the 7900XTX fork's
            // Low); VIctory-NVIDIA's default (0) keeps every level, sharper, more memory.
            "VICTORY_LEVELS_ON_DEMAND=1",
            "VICTORY_MEMORY_CARD_MB=1024",
            "VICTORY_CARD_BUFFERS_MB=1024",
            "VICTORY_INPLACE_MB=2048",
            "VICTORY_KEEP_SNAPSHOTS_MB=128",
            "VICTORY_UPLOAD_AHEAD=0",
            // (No VICTORY_PIPELINE_WORKERS: at 2, draws waited for pipelines, 211 a frame dropped
            // on average, peaks of 5,926; the fork sizes the workers from cores and RAM itself.)
        ]),
        // (Not a lighter Mid for 8 GB cards, textures 3584 with Low's other reserves: on the
        // RX 6650 XT it looked like Low, textures waiting again; run of 2026-12-01 20:07. Mid
        // stays as it was, whose run of 19:57 had the textures but lost the device after 4 min.)
        // 7900XTX fork's "-Low" for a card over 8 GB.
        Tier::Mid => s.extend(["VICTORY_TEXTURE_BUDGET_MB=4096", "VICTORY_MEMORY_CARD_MB=2048"]),
        // The fork's own settings.
        Tier::High => {}
    }
    // (Not the 7900XTX fork's thread cuts for 12 threads, THIN 4 / VIEW 3 / UNDER 2 / JOIN_PARTS 4:
    // on the Ryzen 5 5600X they gave 9.2 fps and the same 73 ms of preparing as without, run of
    // 2026-12-01 16:00.)
    // (Not VICTORY_INPLACE=2 with card copies cut to 512 MB and textures at 3072, run of
    // 2026-12-01 16:11: 905 windows of view memory were turned down, the copies stayed ~89 MB
    // a frame, the fetches back went from ~20 to ~80 ms: 6.1 fps against ~10.)
    if choice.compat {
        s.extend(["VICTORY_THIN=0", "VICTORY_JOIN_PARTS=1"]);
    }
    if choice.diag {
        s.push("VICTORY_D3D12_DRED=light");
    }
    if matches!(choice.framegen, FrameGen::AmdFsr | FrameGen::AmdFsrLs) {
        // Two frames shown for each one rendered; frame generation takes 1.5-2 GB of the card.
        s.extend(["VICTORY_FSR_FRAMEGEN=1", "VICTORY_FRAMEGEN_X=2", "VICTORY_FSR_WITHOUT_DLSS=1", "VICTORY_TEXTURE_ROOM_PERCENT=80"]);
        // The scene at the Series S's own 1280x720: frame generation alone sets VIctory's
        // upscaler mode to DLAA (`streamline::Asked::from_env`: "keeps the scene at the
        // output's size"), the title then sized its buffers for 1920x1080 and one of 8.5 MB did
        // not fit its pool: the stop at +0x2219650 through +0x4fac3c0 (runs of 2026-12-01 16:22
        // and 16:38, the second without the FidelityFX relay). Quality is 2/3 of 1920x1080.
        s.push("VICTORY_DLSS_MODE=quality");
        // FSR 3 frame generation presents from the line of submissions (`queue::line_on`), which
        // only VICTORY_THIN starts by itself: with compatibility's THIN=0 it stayed off ("the line
        // of submissions did not start; frame generation stays off", runs of 2026-12-02 10:58-11:48).
        if choice.compat {
            s.push("VICTORY_ASYNC_SUBMIT=1");
        }
        // X3 to X6 (FSR 3 alone, not with Lossless Scaling): VIctory's frame generation presents in
        // place of FidelityFX's swap chain; FidelityFX stays loaded for the title's motion vectors.
        if matches!(choice.framegen, FrameGen::AmdFsr) {
            match choice.fgx {
                3 => s.push("VICTORY_WARP_X=3"),
                4 => s.push("VICTORY_WARP_X=4"),
                6 => s.push("VICTORY_WARP_X=6"),
                _ => {}
            }
        }
    }
    s.into_iter().map(str::to_owned).collect()
}

/// The `--fps` of `args` replaced by `cap` (the ini's `fps=`, 1 to 1000); anything else leaves
/// the tier's own.
pub fn cap_fps(args: &mut [String], cap: Option<&str>) {
    let Some(cap) = cap.and_then(|c| c.trim().parse::<u32>().ok()).filter(|c| (1..=1000).contains(c)) else { return };
    if let Some(i) = args.iter().position(|a| a == "--fps")
        && let Some(v) = args.get_mut(i + 1)
    {
        *v = cap.to_string();
    }
}

/// Lines of the F1 menu's `victory-settings.txt` that `play` puts over its options: removed so
/// that the launcher's console, picture, DLSS and frame cap are the ones used. The menu's other
/// switches stay.
pub const MENU_KEYS_OVERRIDDEN: [&str; 7] = [
    "VICTORY_MENU_CONSOLE",
    "VICTORY_MENU_RES",
    "VICTORY_MENU_S_RES",
    "VICTORY_MENU_DLSS",
    "VICTORY_MENU_FPS",
    "VICTORY_MENU_FRAMEGEN",
    "VICTORY_MENU_FG_TYPE",
];

pub fn strip_menu(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let key = line.split_once('=').map_or("", |(k, _)| k.trim());
        // Darner's `darner-settings.txt` names the same keys `DARNER_MENU_...`.
        let key = key.strip_prefix("DARNER_").map_or_else(|| key.to_owned(), |rest| format!("VICTORY_{rest}"));
        if !MENU_KEYS_OVERRIDDEN.contains(&key.as_str()) {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hw(vram_gb: u64, ram_gb: u64) -> Hardware {
        Hardware { gpu: String::new(), vram_mb: vram_gb * 1024, ram_mb: ram_gb * 1024, threads: 12, cpu_zen3: true }
    }

    #[test]
    fn tiers() {
        assert_eq!(recommend(&hw(8, 16)), Tier::Low); // RX 6650 XT, 16 GB
        assert_eq!(recommend(&hw(12, 16)), Tier::Low);
        assert_eq!(recommend(&hw(12, 32)), Tier::Mid);
        assert_eq!(recommend(&hw(16, 32)), Tier::High);
        assert_eq!(recommend(&hw(24, 64)), Tier::High);
        assert_eq!(recommend(&Hardware::default()), Tier::Low);
        // 15.9 GB visible of 16 GB installed still counts as 16.
        assert_eq!(recommend(&Hardware { ram_mb: 16298, vram_mb: 16 * 1024, ..Default::default() }), Tier::Low);
    }

    #[test]
    fn low_series_s() {
        let c = Choice { console: Console::SeriesS, tier: Tier::Low, preload: false, compat: false, diag: false, framegen: FrameGen::Off, small_card: true, fgx: 2 };
        let a = play_args(&c, "G:\\game.exe");
        assert_eq!(&a[..4], ["play", "G:\\game.exe", "--no-framegen-ready", "--series-s"]);
        assert!(a.windows(2).any(|w| w == ["--dlss", "off"]));
        assert!(a.windows(2).any(|w| w == ["--fps", "30"]));
        assert!(a.windows(2).any(|w| w == ["--set", "VICTORY_TEXTURE_BUDGET_MB=2048"]));
        assert!(!a.iter().any(|s| s.starts_with("VICTORY_THIN_THREADS") || s.starts_with("VICTORY_INPLACE=")));
        assert!(a.windows(2).any(|w| w == ["--set", "VICTORY_LEVELS_ON_DEMAND=1"]));
        assert!(!a.iter().any(|s| s.starts_with("VICTORY_PIPELINE_WORKERS")));
        assert!(a.windows(2).any(|w| w == ["--set", "VICTORY_VRAM_BUDGET_MB=5120"]));
        assert!(a.windows(2).any(|w| w == ["--set", "VICTORY_PORT_CONSTANTS=1"]));
        assert!(!a.iter().any(|s| s.starts_with("VICTORY_PORT_DESCRIPTORS")));
        assert!(!a.iter().any(|s| s.starts_with("VICTORY_PORT_CBV")));
        assert!(!a.iter().any(|s| s == "--preload" || s.starts_with("VICTORY_THIN=")));
    }

    #[test]
    fn high_series_x_with_options() {
        let c = Choice { console: Console::SeriesX, tier: Tier::High, preload: true, compat: true, diag: true, framegen: FrameGen::Nvidia, small_card: true, fgx: 2 };
        let a = play_args(&c, "x.exe");
        assert!(a.windows(2).any(|w| w == ["--res", "1440"]));
        assert!(a.iter().any(|s| s == "--preload"));
        assert!(a.iter().any(|s| s == "VICTORY_THIN=0"));
        assert!(a.iter().any(|s| s == "VICTORY_D3D12_DRED=light"));
        assert!(!a.iter().any(|s| s.starts_with("VICTORY_TEXTURE_BUDGET_MB")));
    }

    #[test]
    fn frame_generation() {
        let mut c = Choice { console: Console::SeriesS, tier: Tier::Low, preload: false, compat: false, diag: false, framegen: FrameGen::Nvidia, small_card: true, fgx: 2 };
        let a = play_args(&c, "x.exe");
        // On top of DLSS, which Low turns on for it; one --dlss only (clap refuses two).
        assert_eq!(a.iter().filter(|s| *s == "--dlss").count(), 1);
        assert!(a.windows(2).any(|w| w == ["--dlss", "quality"]));
        assert!(a.windows(2).any(|w| w == ["--framegen", "2"]));
        assert!(a.windows(2).any(|w| w == ["--fg-type", "auto"]));
        // AMD's is Lossless Scaling, outside the layer: nothing for `play`.
        c.framegen = FrameGen::Amd;
        let a = play_args(&c, "x.exe");
        assert!(a.windows(2).any(|w| w == ["--dlss", "off"]));
        assert!(!a.iter().any(|s| s == "--framegen" || s == "--fg-type"));
        // FSR 3 without DLSS: switches only, DLSS stays off on Low.
        c.framegen = FrameGen::AmdFsr;
        let a = play_args(&c, "x.exe");
        assert!(a.windows(2).any(|w| w == ["--dlss", "off"]));
        assert!(a.windows(2).any(|w| w == ["--set", "VICTORY_FSR_WITHOUT_DLSS=1"]));
        assert!(a.windows(2).any(|w| w == ["--set", "VICTORY_DLSS_MODE=quality"]));
        assert!(!a.iter().any(|s| s.starts_with("VICTORY_FFX_NO_INTERPOSE")));
        assert!(a.windows(2).any(|w| w == ["--set", "VICTORY_FSR_FRAMEGEN=1"]));
        assert!(!a.iter().any(|s| s == "--framegen"));
        assert_eq!(framegen_for("AMD Radeon RX 6650 XT"), FrameGen::Amd);
        assert_eq!(framegen_for("NVIDIA GeForce RTX 4070"), FrameGen::Nvidia);
        assert_eq!(framegen_for("Intel(R) UHD Graphics"), FrameGen::Off);
    }

    #[test]
    fn fps_cap() {
        let mut a: Vec<String> = ["--dlss", "off", "--fps", "1000", "--framegen", "2"].map(str::to_owned).to_vec();
        cap_fps(&mut a, Some("22"));
        assert_eq!(a[3], "22");
        for bad in [None, Some("0"), Some("abc"), Some("5000")] {
            cap_fps(&mut a, bad);
            assert_eq!(a[3], "22");
        }
    }

    #[test]
    fn menu_lines() {
        let t = "VICTORY_MENU_CONSOLE=series-x\r\nVICTORY_WATER_LIGHT=1\nVICTORY_MENU_FPS=60\nVICTORY_MENU_FRAMEGEN=0\n";
        assert_eq!(strip_menu(t), "VICTORY_WATER_LIGHT=1\r\n");
        let d = "DARNER_MENU_CONSOLE=series-x\nDARNER_WATER_LIGHT=1\nDARNER_MENU_FG_TYPE=fsr\n";
        assert_eq!(strip_menu(d), "DARNER_WATER_LIGHT=1\r\n");
    }
}

/// Whether a CPU (its CPUID vendor and family, base and extended added) runs code built for
/// `znver3`: AMD from family 19h (Zen 3 and Zen 4) on, 1Ah being Zen 5. Intel's lack SSE4a and
/// CLZERO, which that target may use.
pub fn runs_znver3(vendor: &str, family: u32) -> bool {
    vendor == "AuthenticAMD" && family >= 0x19
}

/// larp (`apps/larp`, gamingwithhomie's fork): the arguments after `larp.exe`. Its own launch
/// scripts run `run <game> --execute --console series-s|series-x`, with the streamed memory's
/// budget its guide gives for the card (`docs/setup-and-quickstart.md`, step 4): 2500 MB at
/// 8 to 10 GB, 3000 at 12, none past (unknown memory counts as small). 2000 at 8 GB was tried
/// (2026-12-10): the card's memory then stayed under the system's budget and the frames were
/// steadier, but the title stopped while loading the world with its tile heap full (1999 of
/// 2000 MB, a breakpoint at its image +0x2279daa); 2500 never stopped it so. `stream=` in the
/// ini still sets another budget.
pub fn larp_args(choice: &Choice, game_exe: &str, vram_mb: u64) -> Vec<String> {
    let console = match choice.console {
        Console::SeriesX => "series-x",
        Console::SeriesS => "series-s",
    };
    let mut a: Vec<String> =
        ["run", game_exe, "--execute", "--console", console].iter().map(|s| (*s).to_owned()).collect();
    let vram_gb = vram_mb.div_ceil(1024);
    let budget = match vram_gb {
        0..=10 => Some(2500),
        11..=12 => Some(3000),
        _ => None,
    };
    if let Some(mb) = budget {
        a.extend(["--stream-budget".to_owned(), mb.to_string()]);
    }
    a
}

/// The ini's `stream=` (MB, 500 to 16000) in place of the card's `--stream-budget`, or added
/// where the card has none; anything else leaves `args` as they are.
pub fn set_stream_budget(args: &mut Vec<String>, mb: Option<&str>) {
    let Some(mb) = mb.and_then(|m| m.trim().parse::<u32>().ok()).filter(|m| (500..=16000).contains(m)) else { return };
    match args.iter().position(|a| a == "--stream-budget") {
        Some(i) if i + 1 < args.len() => args[i + 1] = mb.to_string(),
        _ => args.extend(["--stream-budget".to_owned(), mb.to_string()]),
    }
}

/// larp's `LARP_...` switches of a choice (its environment; it has no `--set`). Upscaler and
/// frame generation are those of its F10 menu (`crates/larp-game/src/settings.rs`): FSR with
/// AMD's frame generation at X2, larp's own (`mvfg`, any card) at X3 and past, up to `mvfg_most`
/// (6 in our own build, 4 in a release package, whose menu has no 5x or 6x: a value it does not
/// take would leave frame generation off); DLSS with NVIDIA's. Never Lossless Scaling: the
/// launcher's AMD choices go to FSR.
pub fn larp_env(choice: &Choice, mvfg_most: u32) -> Vec<(String, String)> {
    let mut e: Vec<(String, String)> = vec![("LARP_LANGUAGE".into(), "fr".into()), ("LARP_DS_TRIGGERS".into(), "1".into())];
    let mut set = |k: &str, v: &str| e.push((k.to_owned(), v.to_owned()));
    match choice.framegen {
        FrameGen::Off => set("LARP_FRAME_GENERATION", "off"),
        FrameGen::Nvidia => {
            set("LARP_UPSCALER", "dlss");
            set("LARP_FRAME_GENERATOR", "dlss");
            set("LARP_FRAME_GENERATION", "2x");
        }
        FrameGen::Amd | FrameGen::AmdFsr | FrameGen::AmdFsrLs => {
            set("LARP_UPSCALER", "fsr");
            if choice.fgx >= 3 && mvfg_most >= 3 {
                set("LARP_FRAME_GENERATOR", "mvfg");
                set("LARP_FRAME_GENERATION", &format!("{}x", choice.fgx.min(mvfg_most.clamp(3, 6))));
            } else {
                set("LARP_FRAME_GENERATOR", "fsr");
                set("LARP_FRAME_GENERATION", "2x");
            }
        }
    }
    e
}


/// How many pipelines larp compiles at once (`LARP_PRELOAD_THREADS`) where its own count is low:
/// on a PC of 16 GB or less it takes 4 (its `memory_cap`, against the ~0.5 GB a driver compile
/// holds), which leaves half of a 12-thread CPU idle while the title waits at its menu for the
/// whole set. 6 there, never more than three quarters of the threads (larp's own AMD cap is 8).
/// `None` elsewhere: larp's default already uses the CPU.
pub fn larp_pipeline_threads(threads: usize, ram_mb: u64) -> Option<usize> {
    (ram_mb > 0 && ram_mb <= 16 * 1024 && threads >= 8).then(|| (threads * 3 / 4).min(6))
}

/// How many pipelines skuza (vodka) compiles at once, before the title and while it plays: two
/// thirds of the threads, 2 to 8 (larp's own AMD cap is 8; 8 of 12 left 2.7 GB free on 16 GB).
pub fn vodka_pipeline_threads(threads: usize) -> usize {
    (threads * 2 / 3).clamp(2, 8)
}

/// The version a larp package's `BUILD.txt` names on its first line (`LARP v1.1.11-amd - ...`).
pub fn larp_version(build: &str) -> Option<(u32, u32, u32)> {
    let line = build.lines().next()?;
    let at = line.find(" v")? + 2;
    let mut parts = line[at..].split(|c: char| !c.is_ascii_digit()).take(3).map(|p| p.parse::<u32>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

#[cfg(test)]
mod larp_tests {
    use super::*;

    #[test]
    fn vodka_compiles_two_thirds_of_the_threads_up_to_eight() {
        assert_eq!(vodka_pipeline_threads(12), 8);
        assert_eq!(vodka_pipeline_threads(16), 8);
        assert_eq!(vodka_pipeline_threads(6), 4);
        assert_eq!(vodka_pipeline_threads(2), 2);
    }

    #[test]
    fn more_pipeline_compiles_only_where_larp_takes_four() {
        assert_eq!(larp_pipeline_threads(12, 16 * 1024 - 300), Some(6));
        assert_eq!(larp_pipeline_threads(8, 16 * 1024), Some(6));
        assert_eq!(larp_pipeline_threads(4, 8 * 1024), None);
        assert_eq!(larp_pipeline_threads(12, 32 * 1024), None);
        assert_eq!(larp_pipeline_threads(12, 0), None);
    }

    #[test]
    fn reads_a_packages_version() {
        assert_eq!(larp_version("LARP v1.1.11-amd - Windows (AMD Radeon) [Pre-release Test]\r\nBranch: x"), Some((1, 1, 11)));
        assert_eq!(larp_version("LARP v1.1.6 - Windows"), Some((1, 1, 6)));
        assert_eq!(larp_version("no version here"), None);
        assert_eq!(larp_version(""), None);
    }

    fn choice(console: Console, framegen: FrameGen, fgx: u32) -> Choice {
        Choice { console, tier: Tier::High, preload: false, compat: false, diag: false, framegen, small_card: true, fgx }
    }

    #[test]
    fn runs_the_game_on_the_console_asked_with_the_cards_budget() {
        let s = choice(Console::SeriesS, FrameGen::Off, 2);
        assert_eq!(larp_args(&s, "G:\\game.exe", 8192), ["run", "G:\\game.exe", "--execute", "--console", "series-s", "--stream-budget", "2500"]);
        assert_eq!(larp_args(&s, "g.exe", 8176)[6], "2500");
        let x = choice(Console::SeriesX, FrameGen::Off, 2);
        assert_eq!(larp_args(&x, "g.exe", 10 * 1024)[6], "2500");
        assert_eq!(larp_args(&x, "g.exe", 12 * 1024)[4..], ["series-x", "--stream-budget", "3000"]);
        assert_eq!(larp_args(&x, "g.exe", 16 * 1024).len(), 5);
        assert!(larp_args(&x, "g.exe", 0).contains(&"2500".to_owned()));
    }

    #[test]
    fn stream_budget_from_the_ini() {
        let s = choice(Console::SeriesS, FrameGen::Off, 2);
        let mut a = larp_args(&s, "g.exe", 8192);
        set_stream_budget(&mut a, Some(" 1800 "));
        assert_eq!(a[5..], ["--stream-budget", "1800"]);
        for bad in [None, Some(""), Some("abc"), Some("100"), Some("99999")] {
            set_stream_budget(&mut a, bad);
            assert_eq!(a[6], "1800");
        }
        let mut big = larp_args(&s, "g.exe", 16 * 1024);
        set_stream_budget(&mut big, Some("4000"));
        assert_eq!(big[5..], ["--stream-budget", "4000"]);
    }

    #[test]
    fn frame_generation_is_larps_own_menu_never_lossless() {
        let get = |c: &Choice, k: &str| larp_env(c, 6).into_iter().find(|(n, _)| n == k).map(|(_, v)| v);
        let off = choice(Console::SeriesS, FrameGen::Off, 2);
        assert_eq!(get(&off, "LARP_FRAME_GENERATION").as_deref(), Some("off"));
        assert_eq!(get(&off, "LARP_UPSCALER"), None);
        for fg in [FrameGen::Amd, FrameGen::AmdFsr, FrameGen::AmdFsrLs] {
            let c = choice(Console::SeriesS, fg, 2);
            assert_eq!((get(&c, "LARP_UPSCALER").as_deref(), get(&c, "LARP_FRAME_GENERATOR").as_deref()), (Some("fsr"), Some("fsr")));
        }
        for (fgx, want) in [(3, "3x"), (4, "4x"), (5, "5x"), (6, "6x"), (8, "6x")] {
            let c = choice(Console::SeriesS, FrameGen::AmdFsr, fgx);
            assert_eq!(get(&c, "LARP_FRAME_GENERATOR").as_deref(), Some("mvfg"));
            assert_eq!(get(&c, "LARP_FRAME_GENERATION").as_deref(), Some(want));
        }
        // A release package's menu stops at 4x.
        let six = choice(Console::SeriesS, FrameGen::AmdFsr, 6);
        let at = |most| larp_env(&six, most).into_iter().find(|(n, _)| n == "LARP_FRAME_GENERATION").map(|(_, v)| v);
        assert_eq!(at(4).as_deref(), Some("4x"));
        // No MVFG at all (VODKA): FSR's own 2x.
        let generator = |most| larp_env(&six, most).into_iter().find(|(n, _)| n == "LARP_FRAME_GENERATOR").map(|(_, v)| v);
        assert_eq!(generator(2).as_deref(), Some("fsr"));
        assert_eq!(at(2).as_deref(), Some("2x"));
        let n = choice(Console::SeriesX, FrameGen::Nvidia, 2);
        assert_eq!(get(&n, "LARP_UPSCALER").as_deref(), Some("dlss"));
    }
}

#[cfg(test)]
mod cpu_tests {
    #[test]
    fn zen3_and_later_only() {
        assert!(super::runs_znver3("AuthenticAMD", 0x19)); // Ryzen 5 5600X
        assert!(super::runs_znver3("AuthenticAMD", 0x1A));
        assert!(!super::runs_znver3("AuthenticAMD", 0x17)); // Zen 2
        assert!(!super::runs_znver3("GenuineIntel", 0x19));
    }
}


#[cfg(test)]
mod x4_tests {
    use super::*;

    #[test]
    fn compatibility_keeps_fsr_frame_generation() {
        let mut c = Choice { console: Console::SeriesS, tier: Tier::Mid, preload: false, compat: true, diag: false, framegen: FrameGen::AmdFsr, small_card: true, fgx: 2 };
        let s = switches(&c);
        assert!(s.iter().any(|x| x == "VICTORY_THIN=0"));
        assert!(s.iter().any(|x| x == "VICTORY_ASYNC_SUBMIT=1"));
        c.framegen = FrameGen::Off;
        assert!(!switches(&c).iter().any(|x| x == "VICTORY_ASYNC_SUBMIT=1"));
        c.framegen = FrameGen::AmdFsr;
        c.compat = false;
        assert!(!switches(&c).iter().any(|x| x == "VICTORY_ASYNC_SUBMIT=1"));
    }

    #[test]
    fn fsr_and_lossless_carry_the_fsr_switches() {
        let c = Choice { console: Console::SeriesS, tier: Tier::Low, preload: false, compat: false, diag: false, framegen: FrameGen::AmdFsrLs, small_card: true, fgx: 2 };
        let s = switches(&c);
        for want in ["VICTORY_FSR_FRAMEGEN=1", "VICTORY_FSR_WITHOUT_DLSS=1", "VICTORY_DLSS_MODE=quality"] {
            assert!(s.iter().any(|x| x == want), "{want}");
        }
    }

    #[test]
    fn fsr_multiplier_past_two_is_victorys_own_frame_generation() {
        let mut c = Choice { console: Console::SeriesS, tier: Tier::High, preload: false, compat: false, diag: false, framegen: FrameGen::AmdFsr, small_card: true, fgx: 2 };
        let warp = |c: &Choice| switches(c).into_iter().filter(|x| x.starts_with("VICTORY_WARP_X=")).collect::<Vec<_>>();
        assert!(warp(&c).is_empty());
        for (fgx, want) in [(3, "VICTORY_WARP_X=3"), (4, "VICTORY_WARP_X=4"), (6, "VICTORY_WARP_X=6")] {
            c.fgx = fgx;
            assert_eq!(warp(&c), [want]);
            // FidelityFX stays loaded for the motion vectors.
            assert!(switches(&c).iter().any(|x| x == "VICTORY_FSR_FRAMEGEN=1"));
        }
        c.framegen = FrameGen::AmdFsrLs;
        assert!(warp(&c).is_empty());
        c.framegen = FrameGen::Off;
        assert!(warp(&c).is_empty());
    }
}

