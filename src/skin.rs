//! The launcher's own drawing: a sunset-gradient window with rounded cards, pill buttons for the
//! choices, switches for the options, a gradient JOUER, gradient title, hover highlights; in the
//! light or dark palette of [`crate::theme`].
//!
//! Every `BUTTON` the windows make goes through [`style_for`]: group boxes become hidden
//! placeholders whose place and text the window paints as cards; check boxes, radio buttons and
//! push buttons become owner-drawn, their checked state kept here ([`checked`], [`set_checked`],
//! [`clicked`]: radio buttons are one per group, a group starting at `WS_GROUP` as Windows does).
//! List boxes are owner-drawn rows. The windows paint their background in `WM_PAINT`
//! ([`paint_window`]) and every control paints the part of it behind itself ([`paint_behind`]),
//! so nothing shows a square box over the gradient.

use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_SELECTED, ODT_BUTTON, ODT_LISTBOX, ODT_STATIC, WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::theme;

/// What a control of ours is, for its drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A group box: painted by its window as a card with its text as title.
    Card,
    /// An option: a switch and its text.
    Toggle,
    /// One of a group's choices (the group's number): a pill, filled when picked.
    Radio(u32),
    /// The main action (a default push button): the sunset gradient.
    Primary,
    /// Any other push button.
    Secondary,
    /// A list box: rows in a rounded well.
    List,
    /// A text field, in a well like the lists'.
    Field,
    /// A label in the softer text colour.
    Dim,
}

struct Ctl {
    kind: Kind,
    parent: isize,
    checked: bool,
    /// The animated hover (0: away, 1: under the mouse) and checked (0: off, 1: on) states,
    /// moved towards the real ones by [`tick`].
    hover: f32,
    on: f32,
}

/// Every control of ours, by window handle.
static CTLS: Mutex<Option<HashMap<isize, Ctl>>> = Mutex::new(None);
/// The radio group being made (the next `WS_GROUP` radio button starts another).
static GROUP: AtomicU32 = AtomicU32::new(0);
/// The control under the mouse (0: none).
static HOT: AtomicIsize = AtomicIsize::new(0);

fn with<R>(f: impl FnOnce(&mut HashMap<isize, Ctl>) -> R) -> R {
    let mut g = CTLS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn kind_of(h: HWND) -> Option<Kind> {
    with(|m| m.get(&(h as isize)).map(|c| c.kind))
}

// ---------------------------------------------------------------- palette

/// 0xAARRGGBB.
#[derive(Clone, Copy)]
struct Palette {
    bg_top: u32,
    bg_bottom: u32,
    card: u32,
    card_border: u32,
    well: u32,
    text: u32,
    dim: u32,
    pill: u32,
    pill_hot: u32,
    pill_border: u32,
    switch_off: u32,
    glow_a: u32,
    glow_b: u32,
    /// What is on: a switch's track, a picked pill, the selected row (from → to).
    on_from: u32,
    on_to: u32,
    /// The line along the top: `on_from` → `on_to` → this.
    line_end: u32,
    /// Cards' titles, and the border a hovered button takes.
    heading: u32,
    /// The big title's letters (from → to).
    title_from: u32,
    title_to: u32,
    /// JOUER (from → to, and as it breathes).
    play_from: u32,
    play_to: u32,
    play_lift_from: u32,
    play_lift_to: u32,
    /// Gold rings on the background (Sonic only).
    rings: bool,
}

const PINK: u32 = 0xFFFF_3D8B;
const ORANGE: u32 = 0xFFFF_8A3D;
const PURPLE: u32 = 0xFF8B_5CF6;
const WHITE: u32 = 0xFFFF_FFFF;

/// The Sonic look (F4), instead of the sunset one.
static SONIC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_sonic(on: bool) {
    SONIC.store(on, Relaxed);
}

pub fn sonic() -> bool {
    SONIC.load(Relaxed)
}

const SONIC_BLUE: u32 = 0xFF1E_6BFF;
const SONIC_CYAN: u32 = 0xFF00_C8FF;
const SONIC_GOLD: u32 = 0xFFFF_D200;
const SONIC_RED: u32 = 0xFFE8_2A1E;

fn palette() -> Palette {
    let sunset = Palette {
        bg_top: 0,
        bg_bottom: 0,
        card: 0,
        card_border: 0,
        well: 0,
        text: 0,
        dim: 0,
        pill: 0,
        pill_hot: 0,
        pill_border: 0,
        switch_off: 0,
        glow_a: 0,
        glow_b: 0,
        on_from: PURPLE,
        on_to: PINK,
        line_end: ORANGE,
        heading: PINK,
        title_from: PINK,
        title_to: ORANGE,
        play_from: PINK,
        play_to: ORANGE,
        play_lift_from: 0xFFFF_6AB0,
        play_lift_to: 0xFFFF_B070,
        rings: false,
    };
    let blue = Palette {
        on_from: SONIC_BLUE,
        on_to: SONIC_CYAN,
        line_end: SONIC_GOLD,
        heading: SONIC_GOLD,
        title_from: SONIC_GOLD,
        title_to: 0xFFFF_8A00,
        play_from: SONIC_RED,
        play_to: 0xFFFF_9A1E,
        play_lift_from: 0xFFFF_5A4A,
        play_lift_to: SONIC_GOLD,
        rings: true,
        ..sunset
    };
    match (sonic(), theme::dark()) {
        (true, true) => Palette {
            bg_top: 0xFF0B_1E5B,
            bg_bottom: 0xFF04_0A24,
            card: 0xE60F_2866,
            card_border: 0xFF1F_47A0,
            well: 0xFF08_1946,
            text: 0xFFF4_F8FF,
            dim: 0xFF9F_B6E8,
            pill: 0xFF15_327A,
            pill_hot: 0xFF1D_4299,
            pill_border: 0xFF2A_55B5,
            switch_off: 0xFF22_407D,
            glow_a: 0x48FF_D200,
            glow_b: 0x5000_A2FF,
            ..blue
        },
        (true, false) => Palette {
            bg_top: 0xFFE6_F3FF,
            bg_bottom: 0xFFC8_E2FF,
            card: 0xF2FF_FFFF,
            card_border: 0xFFB6_D1F3,
            well: 0xFFF1_F7FF,
            text: 0xFF0B_1E5B,
            dim: 0xFF4C_6799,
            pill: 0xFFE2_EEFC,
            pill_hot: 0xFFD2_E4FA,
            pill_border: 0xFFC0_D6F2,
            switch_off: 0xFFB4_CAEA,
            glow_a: 0x40FF_D200,
            glow_b: 0x3800_A2FF,
            heading: 0xFF1E_5BE0,
            title_from: SONIC_BLUE,
            title_to: 0xFF0B_3BB8,
            ..blue
        },
        (false, true) => Palette {
            bg_top: 0xFF15_1026,
            bg_bottom: 0xFF0A_0714,
            card: 0xE61C_1730,
            card_border: 0xFF2E_2649,
            well: 0xFF13_0F22,
            text: 0xFFF2_EFFA,
            dim: 0xFFA9_A1C6,
            pill: 0xFF27_2142,
            pill_hot: 0xFF35_2C58,
            pill_border: 0xFF3A_3160,
            switch_off: 0xFF3A_3358,
            glow_a: 0x50FF_3D8B,
            glow_b: 0x408B_5CF6,
            ..sunset
        },
        (false, false) => Palette {
            bg_top: 0xFFFA_F6FF,
            bg_bottom: 0xFFEF_E9F8,
            card: 0xF2FF_FFFF,
            card_border: 0xFFE4_DDF1,
            well: 0xFFF7_F4FC,
            text: 0xFF1C_1530,
            dim: 0xFF6E_6788,
            pill: 0xFFF1_EDF8,
            pill_hot: 0xFFE7_E0F4,
            pill_border: 0xFFDD_D5EC,
            switch_off: 0xFFCF_C7E2,
            glow_a: 0x38FF_3D8B,
            glow_b: 0x308B_5CF6,
            ..sunset
        },
    }
}

/// 0xAARRGGBB to a GDI colour.
fn gdi(c: u32) -> u32 {
    (c >> 16 & 0xFF) | (c & 0xFF00) | (c & 0xFF) << 16
}

/// The window's background at its top (the logo is drawn on it).
pub fn top_colour() -> u32 {
    palette().bg_top
}

// ---------------------------------------------------------------- fonts

struct Fonts {
    normal: isize,
    semibold: isize,
    small: isize,
    card: isize,
    big: isize,
    title_px: f32,
}

static FONTS: OnceLock<Fonts> = OnceLock::new();

/// The fonts, for the screen's `dpi`; once, before the first window.
pub fn init(dpi: u32) {
    let face: Vec<u16> = "Segoe UI".encode_utf16().chain(Some(0)).collect();
    let semi: Vec<u16> = "Segoe UI Semibold".encode_utf16().chain(Some(0)).collect();
    // SAFETY: plain GDI fonts kept for the process.
    let mk = |pt: i32, weight: i32, f: &[u16]| unsafe {
        CreateFontW(-(pt * dpi as i32 / 72), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, f.as_ptr()) as isize
    };
    let _ = FONTS.set(Fonts {
        normal: mk(10, FW_NORMAL as i32, &face),
        semibold: mk(10, FW_SEMIBOLD as i32, &semi),
        small: mk(9, FW_NORMAL as i32, &face),
        card: mk(9, FW_BOLD as i32, &face),
        big: mk(13, FW_BOLD as i32, &face),
        title_px: 26.0 * dpi as f32 / 72.0,
    });
    // SAFETY: GDI+ started once for the process (the logo starts it too; a second start is
    // counted by GDI+ itself).
    unsafe {
        let mut token = 0usize;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
        GdiplusStartup(&mut token, &input, std::ptr::null_mut());
    }
    start_clock();
}

fn fonts() -> &'static Fonts {
    FONTS.get().expect("skin::init before the windows")
}

fn scale() -> f32 {
    crate::ui().scale
}

fn px(v: i32) -> i32 {
    (v as f32 * scale()).round() as i32
}

// ---------------------------------------------------------------- controls

/// The style a control is made with, and what it is (`None`: drawn by Windows).
pub fn style_for(class: &str, style: u32) -> (u32, Option<Kind>) {
    let owner = BS_OWNERDRAW as u32;
    match class.to_ascii_uppercase().as_str() {
        "BUTTON" => {
            let base = style & !0xF;
            match style & 0xF {
                // BS_GROUPBOX: a hidden placeholder.
                7 => (style & !WS_VISIBLE, Some(Kind::Card)),
                // BS_CHECKBOX, BS_AUTOCHECKBOX, BS_3STATE, BS_AUTO3STATE.
                2 | 3 | 5 | 6 => (base | owner, Some(Kind::Toggle)),
                // BS_RADIOBUTTON, BS_AUTORADIOBUTTON.
                4 | 9 => {
                    let group = if style & WS_GROUP != 0 { GROUP.fetch_add(1, Relaxed) + 1 } else { GROUP.load(Relaxed) };
                    (base | owner, Some(Kind::Radio(group)))
                }
                1 => (base | owner, Some(Kind::Primary)),
                _ => (base | owner, Some(Kind::Secondary)),
            }
        }
        "LISTBOX" => ((style & !WS_BORDER) | LBS_OWNERDRAWFIXED as u32 | LBS_HASSTRINGS as u32, Some(Kind::List)),
        "EDIT" => (style & !WS_BORDER, Some(Kind::Field)),
        _ => (style, None),
    }
}

/// Keeps `h` (made with [`style_for`]'s style) as a control of `kind`.
pub fn register(h: HWND, parent: HWND, kind: Kind) {
    with(|m| m.insert(h as isize, Ctl { kind, parent: parent as isize, checked: false, hover: 0.0, on: 0.0 }));
    if matches!(kind, Kind::Toggle | Kind::Radio(_) | Kind::Primary | Kind::Secondary) {
        // SAFETY: our own control; the subclass lives as long as it.
        unsafe { SetWindowSubclass(h, Some(hover), 1, 0) };
    }
}

// ---------------------------------------------------------------- animation

/// How long a hover or a switch takes to change, in seconds.
const TRANSITION: f32 = 0.18;
/// How long a window takes to fade in, in seconds.
const FADE_IN: f32 = 0.30;

static START: OnceLock<Instant> = OnceLock::new();
static LAST_TICK: Mutex<Option<Instant>> = Mutex::new(None);
/// The windows fading in, with their opacity so far.
static FADES: Mutex<Vec<(isize, f32)>> = Mutex::new(Vec::new());
static FRAME: AtomicU32 = AtomicU32::new(0);

/// Seconds since the launcher started (the JOUER button's breathing and shine).
fn now() -> f32 {
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

fn approach(v: f32, target: f32, step: f32) -> f32 {
    if (target - v).abs() <= step { target } else { v + step.copysign(target - v) }
}

/// Smooth start and end of a 0..1 move.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The animation clock: one thread timer (60 a second) for every window of ours.
fn start_clock() {
    START.get_or_init(Instant::now);
    // SAFETY: a thread timer with a callback, dispatched by the message loop of this thread.
    unsafe { SetTimer(std::ptr::null_mut(), 0, 16, Some(tick)) };
}

unsafe extern "system" fn tick(_: HWND, _: u32, _: usize, _: u32) {
    let now = Instant::now();
    let dt = {
        let mut last = LAST_TICK.lock().unwrap_or_else(|e| e.into_inner());
        let dt = last.map_or(0.016, |l| now.duration_since(l).as_secs_f32()).clamp(0.0, 0.1);
        *last = Some(now);
        dt
    };
    let frame = FRAME.fetch_add(1, Relaxed);
    let hot = HOT.load(Relaxed);
    let step = dt / TRANSITION;
    // The controls whose look moved; JOUER breathes all the time (30 times a second).
    let moved: Vec<isize> = with(|m| {
        m.iter_mut()
            .filter_map(|(k, c)| {
                if !matches!(c.kind, Kind::Toggle | Kind::Radio(_) | Kind::Primary | Kind::Secondary) {
                    return None;
                }
                let before = (c.hover, c.on);
                c.hover = approach(c.hover, if *k == hot { 1.0 } else { 0.0 }, step);
                c.on = approach(c.on, if c.checked { 1.0 } else { 0.0 }, step);
                ((c.kind == Kind::Primary && frame % 2 == 0) || before != (c.hover, c.on)).then_some(*k)
            })
            .collect()
    });
    for h in moved {
        redraw(h as HWND);
    }
    let mut fades = FADES.lock().unwrap_or_else(|e| e.into_inner());
    fades.retain_mut(|(h, a)| {
        *a = (*a + dt / FADE_IN).min(1.0);
        let hwnd = *h as HWND;
        // SAFETY: a top-level window of ours (gone: the calls fail harmlessly).
        unsafe {
            if IsWindow(hwnd) == 0 {
                return false;
            }
            SetLayeredWindowAttributes(hwnd, 0, (ease(*a) * 255.0) as u8, LWA_ALPHA);
            if *a >= 1.0 {
                // Opaque again: back to a plain window (layered ones draw slower).
                SetWindowLongW(hwnd, GWL_EXSTYLE, GetWindowLongW(hwnd, GWL_EXSTYLE) & !(WS_EX_LAYERED as i32));
                RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME);
                return false;
            }
        }
        true
    });
}

/// `hwnd` (a top-level window of ours, not shown yet) fades in when shown.
pub fn fade_in(hwnd: HWND) {
    // SAFETY: our own window.
    unsafe {
        SetWindowLongW(hwnd, GWL_EXSTYLE, GetWindowLongW(hwnd, GWL_EXSTYLE) | WS_EX_LAYERED as i32);
        SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
    }
    FADES.lock().unwrap_or_else(|e| e.into_inner()).push((hwnd as isize, 0.0));
}

/// `h`'s animated (hover, on), eased.
fn anim_of(h: HWND) -> (f32, f32) {
    with(|m| m.get(&(h as isize)).map_or((0.0, 0.0), |c| (ease(c.hover), ease(c.on))))
}

/// `a` to `b` by `t`, every channel (alpha too) of 0xAARRGGBB.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    (0..4).fold(0, |acc, i| {
        let (x, y) = ((a >> (i * 8) & 0xFF) as f32, (b >> (i * 8) & 0xFF) as f32);
        acc | ((x + (y - x) * t).round() as u32) << (i * 8)
    })
}

/// `c` with its alpha times `t`.
fn alpha(c: u32, t: f32) -> u32 {
    (((c >> 24) as f32 * t.clamp(0.0, 1.0)).round() as u32) << 24 | (c & 0x00FF_FFFF)
}

fn is_card(h: HWND) -> bool {
    kind_of(h) == Some(Kind::Card)
}

pub fn checked(h: HWND) -> bool {
    with(|m| m.get(&(h as isize)).is_some_and(|c| c.checked))
}

pub fn set_checked(h: HWND, on: bool) {
    let group = with(|m| {
        let c = m.get_mut(&(h as isize))?;
        c.checked = on;
        match c.kind {
            Kind::Radio(g) if on => Some((g, c.parent)),
            _ => None,
        }
    });
    // A radio button picked: the others of its group let go.
    if let Some((g, parent)) = group {
        let others: Vec<isize> = with(|m| {
            m.iter_mut()
                .filter(|(k, c)| **k != h as isize && c.parent == parent && c.kind == Kind::Radio(g) && c.checked)
                .map(|(k, c)| {
                    c.checked = false;
                    *k
                })
                .collect()
        });
        for o in others {
            redraw(o as HWND);
        }
    }
    redraw(h);
}

fn redraw(h: HWND) {
    // SAFETY: a control of ours (a gone one: the call fails harmlessly).
    unsafe { InvalidateRect(h, std::ptr::null(), 0) };
}

/// A `BN_CLICKED` from `h`: a switch flips, a pill is picked. Before the window's own handling.
pub fn clicked(h: HWND) {
    match kind_of(h) {
        Some(Kind::Toggle) => set_checked(h, !checked(h)),
        Some(Kind::Radio(_)) => set_checked(h, true),
        _ => {}
    }
}

/// `h`'s text changed: a card's title is painted by its window, which paints it again.
pub fn text_changed(h: HWND) {
    if is_card(h) {
        let parent = with(|m| m.get(&(h as isize)).map(|c| c.parent)).unwrap_or(0) as HWND;
        if let Some(r) = rect_in_parent(h) {
            // SAFETY: our own window.
            unsafe { InvalidateRect(parent, &r, 0) };
        }
    }
}

/// The hover highlight: the control under the mouse drawn again, and again when the mouse goes.
unsafe extern "system" fn hover(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let old = HOT.swap(h as isize, Relaxed);
            if old != h as isize {
                if old != 0 {
                    redraw(old as HWND);
                }
                redraw(h);
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                // SAFETY: our own control.
                unsafe { TrackMouseEvent(&mut t) };
            }
        }
        WM_MOUSELEAVE => {
            if HOT.compare_exchange(h as isize, 0, Relaxed, Relaxed).is_ok() {
                redraw(h);
            }
        }
        // Two quick clicks are two clicks (owner-drawn buttons would make the second a double
        // click, which flips nothing).
        // SAFETY: the same message, as a press.
        WM_LBUTTONDBLCLK => return unsafe { DefSubclassProc(h, WM_LBUTTONDOWN, wp, lp) },
        WM_ERASEBKGND => return 1,
        // Gone (the Mods window closed): no longer animated.
        WM_NCDESTROY => {
            with(|m| m.remove(&(h as isize)));
            let _ = HOT.compare_exchange(h as isize, 0, Relaxed, Relaxed);
        }
        _ => {}
    }
    // SAFETY: the next handler.
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

// ---------------------------------------------------------------- GDI+ helpers

struct G(*mut GpGraphics);

impl G {
    fn new(hdc: HDC, off: (i32, i32)) -> Option<G> {
        let mut g = std::ptr::null_mut();
        // SAFETY: a live HDC; the graphics deleted in Drop.
        unsafe {
            if GdipCreateFromHDC(hdc, &mut g) != Ok || g.is_null() {
                return None;
            }
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
            if off != (0, 0) {
                GdipTranslateWorldTransform(g, -off.0 as f32, -off.1 as f32, MatrixOrderPrepend);
            }
        }
        Some(G(g))
    }

    fn rounded(&self, r: RECT, radius: i32) -> *mut GpPath {
        let mut p = std::ptr::null_mut();
        let (x, y, w, h) = (r.left, r.top, (r.right - r.left).max(1), (r.bottom - r.top).max(1));
        let d = (radius * 2).min(w).min(h).max(1);
        // SAFETY: a new path, deleted by the caller.
        unsafe {
            GdipCreatePath(FillModeAlternate, &mut p);
            GdipAddPathArcI(p, x, y, d, d, 180.0, 90.0);
            GdipAddPathArcI(p, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArcI(p, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArcI(p, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(p);
        }
        p
    }

    fn fill_path(&self, path: *mut GpPath, brush: Brush) {
        // SAFETY: live objects; the brush deleted here.
        unsafe {
            GdipFillPath(self.0, brush.0, path);
        }
    }

    fn fill_round(&self, r: RECT, radius: i32, brush: Brush) {
        let p = self.rounded(r, radius);
        self.fill_path(p, brush);
        // SAFETY: the path made above.
        unsafe { GdipDeletePath(p) };
    }

    fn stroke_round(&self, r: RECT, radius: i32, colour: u32, width: f32) {
        let p = self.rounded(r, radius);
        // SAFETY: live objects, deleted here.
        unsafe {
            let mut pen = std::ptr::null_mut();
            GdipCreatePen1(colour, width, UnitPixel, &mut pen);
            GdipDrawPath(self.0, pen, p);
            GdipDeletePen(pen);
            GdipDeletePath(p);
        }
    }

    /// Further drawing only inside the rounded rectangle `r`.
    fn clip_round(&self, r: RECT, radius: i32) {
        let p = self.rounded(r, radius);
        // SAFETY: live objects; the path is copied into the clip.
        unsafe {
            GdipSetClipPath(self.0, p, CombineModeReplace);
            GdipDeletePath(p);
        }
    }

    fn fill_rect(&self, r: RECT, brush: Brush) {
        // SAFETY: live objects.
        unsafe { GdipFillRectangleI(self.0, brush.0, r.left, r.top, r.right - r.left, r.bottom - r.top) };
    }

    /// A soft glow: an ellipse whose colour fades from `colour` at its centre to nothing.
    fn glow(&self, r: RECT, colour: u32) {
        // SAFETY: live objects, deleted here.
        unsafe {
            let mut p = std::ptr::null_mut();
            GdipCreatePath(FillModeAlternate, &mut p);
            GdipAddPathEllipseI(p, r.left, r.top, r.right - r.left, r.bottom - r.top);
            let mut b = std::ptr::null_mut();
            if GdipCreatePathGradientFromPath(p, &mut b) == Ok && !b.is_null() {
                GdipSetPathGradientCenterColor(b, colour);
                let edge = [colour & 0x00FF_FFFF];
                let mut n = 1;
                GdipSetPathGradientSurroundColorsWithCount(b, edge.as_ptr(), &mut n);
                GdipFillPath(self.0, b.cast(), p);
                GdipDeleteBrush(b.cast());
            }
            GdipDeletePath(p);
        }
    }

    /// `text` as gradient letters in `r` (bold Segoe UI, `size` pixels).
    fn gradient_text(&self, text: &str, r: RECT, size: f32, from: u32, to: u32) {
        let name: Vec<u16> = "Segoe UI".encode_utf16().chain(Some(0)).collect();
        let t: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: live objects, deleted here.
        unsafe {
            let mut family = std::ptr::null_mut();
            if GdipCreateFontFamilyFromName(name.as_ptr(), std::ptr::null_mut(), &mut family) != Ok {
                return;
            }
            let mut p = std::ptr::null_mut();
            GdipCreatePath(FillModeAlternate, &mut p);
            let layout = Rect { X: r.left, Y: r.top, Width: r.right - r.left, Height: r.bottom - r.top };
            GdipAddPathStringI(p, t.as_ptr(), t.len() as i32, family, FontStyleBold, size, &layout, std::ptr::null());
            self.fill_path(p, Brush::line(r, from, to, true));
            GdipDeletePath(p);
            GdipDeleteFontFamily(family);
        }
    }
}

impl Drop for G {
    fn drop(&mut self) {
        // SAFETY: made in `new`.
        unsafe { GdipDeleteGraphics(self.0) };
    }
}

struct Brush(*mut GpBrush);

impl Brush {
    fn solid(c: u32) -> Brush {
        let mut b = std::ptr::null_mut();
        // SAFETY: a new brush, deleted in Drop.
        unsafe { GdipCreateSolidFill(c, &mut b) };
        Brush(b.cast())
    }

    fn line(r: RECT, from: u32, to: u32, horizontal: bool) -> Brush {
        let rect = Rect { X: r.left, Y: r.top, Width: (r.right - r.left).max(1), Height: (r.bottom - r.top).max(1) };
        let mut b = std::ptr::null_mut();
        let mode = if horizontal { LinearGradientModeHorizontal } else { LinearGradientModeVertical };
        // SAFETY: a new brush, deleted in Drop. (Wrap mode 0: tile.)
        unsafe { GdipCreateLineBrushFromRectI(&rect, from, to, mode, 0, &mut b) };
        Brush(b.cast())
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: made above.
            unsafe { GdipDeleteBrush(self.0) };
        }
    }
}

fn inflate(r: RECT, d: i32) -> RECT {
    RECT { left: r.left - d, top: r.top - d, right: r.right + d, bottom: r.bottom + d }
}

/// `h`'s rectangle in its parent's client coordinates.
fn rect_in_parent(h: HWND) -> Option<RECT> {
    // SAFETY: plain queries on windows of ours.
    unsafe {
        let parent = GetParent(h);
        let mut r: RECT = std::mem::zeroed();
        if parent.is_null() || GetWindowRect(h, &mut r) == 0 {
            return None;
        }
        let mut pts = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
        MapWindowPoints(std::ptr::null_mut(), parent, pts.as_mut_ptr(), 2);
        Some(RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y })
    }
}

fn text_of(h: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: the buffer's length given.
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn draw_text(hdc: HDC, text: &str, r: RECT, font: isize, colour: u32, flags: u32) {
    let t: Vec<u16> = text.encode_utf16().collect();
    let mut r = r;
    // SAFETY: a live HDC; the old font put back.
    unsafe {
        let old = SelectObject(hdc, font as HGDIOBJ);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, gdi(colour));
        DrawTextW(hdc, t.as_ptr(), t.len() as i32, &mut r, flags);
        SelectObject(hdc, old);
    }
}

// ---------------------------------------------------------------- the window

/// The window's background (gradient, glows, cards and their titles, list wells) on `hdc`, whose
/// (0, 0) is the window's client point `off`.
fn paint_background(hwnd: HWND, hdc: HDC, off: (i32, i32)) {
    let pal = palette();
    // SAFETY: our own window.
    let rc = unsafe {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        rc
    };
    let (cw, ch) = (rc.right.max(1), rc.bottom.max(1));
    let ours: Vec<(isize, Kind)> =
        with(|m| m.iter().filter(|(_, c)| c.parent == hwnd as isize).map(|(k, c)| (*k, c.kind)).collect());
    let cards: Vec<(RECT, String)> = ours
        .iter()
        .filter(|(_, k)| *k == Kind::Card)
        .filter_map(|(h, _)| Some((rect_in_parent(*h as HWND)?, text_of(*h as HWND))))
        .filter(|(r, _)| r.right > r.left && r.bottom > r.top)
        .collect();
    let lists: Vec<RECT> =
        ours.iter().filter(|(_, k)| matches!(k, Kind::List | Kind::Field)).filter_map(|(h, _)| rect_in_parent(*h as HWND)).collect();
    if let Some(g) = G::new(hdc, off) {
        g.fill_rect(rc, Brush::line(rc, pal.bg_top, pal.bg_bottom, false));
        g.glow(RECT { left: cw * 55 / 100, top: -ch * 45 / 100, right: cw * 125 / 100, bottom: ch * 45 / 100 }, pal.glow_a);
        g.glow(RECT { left: -cw * 25 / 100, top: ch * 40 / 100, right: cw * 35 / 100, bottom: ch * 130 / 100 }, pal.glow_b);
        // The sunset line along the top.
        let line = RECT { left: 0, top: 0, right: cw, bottom: px(3) };
        g.fill_rect(RECT { right: cw / 2 + 1, ..line }, Brush::line(RECT { right: cw / 2 + 1, ..line }, pal.on_from, pal.on_to, true));
        g.fill_rect(RECT { left: cw / 2, ..line }, Brush::line(RECT { left: cw / 2, ..line }, pal.on_to, pal.line_end, true));
        for (r, _) in &cards {
            g.fill_round(*r, px(14), Brush::solid(pal.card));
            g.stroke_round(*r, px(14), pal.card_border, 1.0);
        }
        for r in &lists {
            let well = inflate(*r, px(4));
            g.fill_round(well, px(8), Brush::solid(pal.well));
            g.stroke_round(well, px(8), pal.card_border, 1.0);
        }
        if pal.rings {
            // A checkered ground along the bottom, and a row of gold rings above it, bottom left
            // (free in both layouts: the bottom buttons are on the right).
            let (sq, strip) = (px(6), px(6));
            let mut x = 0;
            while x < cw {
                let dark = (x / sq) % 2 == 0;
                for (row, top) in [(0, ch - strip), (1, ch - strip / 2)] {
                    let c = if dark == (row == 0) { 0xFF8A_4B1E } else { 0xFFD9_8A35 };
                    g.fill_rect(RECT { left: x, top, right: x + sq, bottom: top + strip / 2 }, Brush::solid(c));
                }
                x += sq;
            }
            let d = px(16);
            for i in 0..5 {
                let r = RECT { left: px(26) + i * px(26), top: ch - strip - px(30), right: 0, bottom: 0 };
                let r = RECT { right: r.left + d, bottom: r.top + d, ..r };
                g.stroke_round(r, d / 2, 0xFFB8_8600, px(4) as f32);
                g.stroke_round(r, d / 2, SONIC_GOLD, px(2) as f32);
            }
        }
    }
    // The cards' titles, in GDI's crisp text.
    for (r, title) in &cards {
        let t = RECT { left: r.left + px(16) - off.0, top: r.top + px(8) - off.1, right: r.right - px(12) - off.0, bottom: r.top + px(28) - off.1 };
        draw_text(hdc, &title.to_uppercase(), t, fonts().card, pal.heading, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
    }
}

/// `WM_PAINT` of one of our windows: its whole background, drawn off screen then shown.
pub fn paint_window(hwnd: HWND) {
    // SAFETY: the window's own paint cycle; every GDI object made here is let go here.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, rc.right.max(1), rc.bottom.max(1));
        let old = SelectObject(mem, bmp as HGDIOBJ);
        paint_background(hwnd, mem, (0, 0));
        BitBlt(hdc, 0, 0, rc.right, rc.bottom, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
    }
}

/// The part of its window's background behind the control `h`, on `hdc` (the control's own).
pub fn paint_behind(h: HWND, hdc: HDC) {
    // SAFETY: plain query.
    let parent = unsafe { GetParent(h) };
    if let Some(r) = rect_in_parent(h) {
        paint_background(parent, hdc, (r.left, r.top));
    }
}

/// `WM_CTLCOLORSTATIC` (labels), `WM_CTLCOLORLISTBOX` (the part of a list below its rows) and
/// `WM_CTLCOLOREDIT` (text fields).
pub fn ctl_color(msg: u32, hdc: HDC, control: HWND) -> LRESULT {
    let pal = palette();
    // SAFETY: the HDC the message hands the window; stock or cached brushes.
    unsafe {
        if msg == WM_CTLCOLORLISTBOX || msg == WM_CTLCOLOREDIT {
            SetBkColor(hdc, gdi(pal.well));
            SetTextColor(hdc, gdi(pal.text));
            return well_brush() as LRESULT;
        }
        paint_behind(control, hdc);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, gdi(if kind_of(control) == Some(Kind::Dim) { pal.dim } else { pal.text }));
        GetStockObject(NULL_BRUSH) as LRESULT
    }
}

/// The lists' background brush for the current palette (made again when the theme changes).
fn well_brush() -> HBRUSH {
    static B: Mutex<(u32, isize)> = Mutex::new((0, 0));
    let want = palette().well;
    let mut b = B.lock().unwrap_or_else(|e| e.into_inner());
    if b.0 != want || b.1 == 0 {
        // SAFETY: plain GDI brushes; the old one let go.
        unsafe {
            if b.1 != 0 {
                DeleteObject(b.1 as HGDIOBJ);
            }
            *b = (want, CreateSolidBrush(gdi(want)) as isize);
        }
    }
    b.1 as HBRUSH
}

/// `WM_MEASUREITEM`: list rows' height.
pub fn measure_item(lp: LPARAM) {
    // SAFETY: the struct the message hands us.
    let m = unsafe { &mut *(lp as *mut MEASUREITEMSTRUCT) };
    if m.CtlType == ODT_LISTBOX {
        m.itemHeight = px(24) as u32;
    }
}

/// `WM_DRAWITEM` for our buttons, list rows and title.
pub fn draw_item(lp: LPARAM) {
    // SAFETY: the struct the message hands us.
    let d = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
    let (w, h) = (d.rcItem.right - d.rcItem.left, d.rcItem.bottom - d.rcItem.top);
    if w <= 0 || h <= 0 {
        return;
    }
    // Drawn off screen, then shown in one go (no flicker on hover).
    // SAFETY: GDI objects made and let go here; the item's HDC is the one handed.
    unsafe {
        let mem = CreateCompatibleDC(d.hDC);
        let bmp = CreateCompatibleBitmap(d.hDC, w, h);
        let old = SelectObject(mem, bmp as HGDIOBJ);
        let r = RECT { left: 0, top: 0, right: w, bottom: h };
        match d.CtlType {
            ODT_BUTTON => draw_button(d, mem, r),
            ODT_STATIC => {
                paint_behind(d.hwndItem, mem);
                if let Some(g) = G::new(mem, (0, 0)) {
                    // A name longer than "VTA VI skuza" is made smaller, not cut.
                    let text = text_of(d.hwndItem);
                    let size = fonts().title_px * (13.0 / text.chars().count().max(13) as f32).max(0.5) * if text.chars().count() > 13 { 0.92 } else { 1.0 };
                    g.gradient_text(&text, r, size, palette().title_from, palette().title_to);
                }
            }
            ODT_LISTBOX => draw_row(d, mem, r),
            _ => {}
        }
        BitBlt(d.hDC, d.rcItem.left, d.rcItem.top, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(mem);
    }
}

fn draw_button(d: &DRAWITEMSTRUCT, hdc: HDC, r: RECT) {
    let pal = palette();
    let kind = kind_of(d.hwndItem).unwrap_or(Kind::Secondary);
    let disabled = d.itemState & ODS_DISABLED != 0;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let (hover, on) = anim_of(d.hwndItem);
    let hover = if disabled { 0.0 } else { hover };
    let text = text_of(d.hwndItem);
    paint_behind(d.hwndItem, hdc);
    let fade = |c: u32| if disabled { (c & 0x00FF_FFFF) | 0x6000_0000 } else { c };
    let centre = DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
    match kind {
        Kind::Toggle => {
            // The switch on the left, its text after it.
            let (sw, sh) = (px(36), px(20));
            let top = (r.bottom - sh) / 2;
            let track = RECT { left: px(2), top, right: px(2) + sw, bottom: top + sh };
            if let Some(g) = G::new(hdc, (0, 0)) {
                // The off track, the gradient fading in over it as the switch goes on.
                g.fill_round(track, sh / 2, Brush::solid(fade(mix(pal.switch_off, pal.pill_hot, hover))));
                if on > 0.0 {
                    g.fill_round(track, sh / 2, Brush::line(track, fade(alpha(pal.on_from, on)), fade(alpha(pal.on_to, on)), true));
                }
                // The knob slides, a little bigger under the mouse.
                let k = sh - px(6) + (hover * px(2) as f32) as i32;
                let (from, to) = (track.left + px(3), track.right - px(3) - k);
                let x = from + ((to - from) as f32 * on).round() as i32;
                let y = top + (sh - k) / 2;
                // SAFETY: live graphics and brushes.
                unsafe {
                    GdipFillEllipseI(g.0, Brush::solid(alpha(0xFF00_0000, 0.25)).0, x, y + 1, k, k);
                    GdipFillEllipseI(g.0, Brush::solid(fade(WHITE)).0, x, y, k, k);
                }
            }
            let t = RECT { left: track.right + px(10), ..r };
            let colour = mix(pal.dim, pal.text, on.max(hover));
            draw_text(hdc, &text, t, fonts().normal, fade(colour), DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
        }
        Kind::Radio(_) => {
            let pill = inflate(r, -px(1));
            let radius = (pill.bottom - pill.top) / 2;
            if let Some(g) = G::new(hdc, (0, 0)) {
                g.fill_round(pill, radius, Brush::solid(fade(mix(pal.pill, pal.pill_hot, hover))));
                g.stroke_round(pill, radius, fade(alpha(mix(pal.pill_border, pal.heading, hover * 0.7), 1.0 - on)), 1.0);
                // The picked one fills with the gradient (and the one let go empties).
                if on > 0.0 {
                    g.fill_round(pill, radius, Brush::line(pill, fade(alpha(pal.on_from, on)), fade(alpha(pal.on_to, on)), true));
                }
            }
            let colour = mix(mix(pal.dim, pal.text, hover), WHITE, on);
            draw_text(hdc, &text, inflate(r, -px(6)), if on > 0.5 { fonts().semibold } else { fonts().normal }, fade(colour), centre);
        }
        Kind::Primary => {
            let b = inflate(r, -px(1));
            let radius = px(12);
            if let Some(g) = G::new(hdc, (0, 0)) {
                let t = now();
                // Breathing: the colours brighten and dim every 2.4 s, more under the mouse.
                let breath = 0.5 - 0.5 * (t * std::f32::consts::TAU / 2.4).cos();
                let lift = (0.25 * breath + 0.75 * hover).min(1.0);
                let (a, c) = if pressed { (mix(pal.play_from, 0xFF00_0000, 0.12), mix(pal.play_to, 0xFF00_0000, 0.12)) } else { (mix(pal.play_from, pal.play_lift_from, lift), mix(pal.play_to, pal.play_lift_to, lift)) };
                g.fill_round(b, radius, Brush::line(b, fade(a), fade(c), true));
                // A light along its top edge.
                let shine = RECT { bottom: b.top + (b.bottom - b.top) / 2, ..b };
                g.fill_round(shine, radius, Brush::line(shine, 0x30FF_FFFF, 0x00FF_FFFF, false));
                // A gleam crossing it every 3.5 s.
                let (bw, period, cross) = (b.right - b.left, 3.5, 0.9);
                let p = (t % period) / cross;
                if !disabled && p < 1.0 {
                    let band = (bw / 3).max(1);
                    let x = b.left - band + ((bw + band) as f32 * ease(p)) as i32;
                    let half = RECT { left: x, right: x + band / 2 + 1, ..b };
                    let other = RECT { left: x + band / 2, right: x + band, ..b };
                    g.clip_round(b, radius);
                    g.fill_rect(half, Brush::line(half, 0x00FF_FFFF, 0x55FF_FFFF, true));
                    g.fill_rect(other, Brush::line(other, 0x55FF_FFFF, 0x00FF_FFFF, true));
                }
            }
            draw_text(hdc, &text, r, fonts().big, fade(WHITE), centre);
        }
        Kind::Secondary => {
            let b = inflate(r, -px(1));
            let radius = px(10);
            if let Some(g) = G::new(hdc, (0, 0)) {
                let fill = if pressed { pal.pill_border } else { mix(pal.pill, pal.pill_hot, hover) };
                g.fill_round(b, radius, Brush::solid(fade(fill)));
                g.stroke_round(b, radius, fade(mix(pal.pill_border, pal.heading, hover)), 1.0 + hover);
            }
            draw_text(hdc, &text, r, fonts().semibold, fade(pal.text), centre);
        }
        _ => {}
    }
}

fn draw_row(d: &DRAWITEMSTRUCT, hdc: HDC, r: RECT) {
    let pal = palette();
    // SAFETY: plain GDI fill of our off-screen bitmap.
    unsafe {
        let b = CreateSolidBrush(gdi(pal.well));
        FillRect(hdc, &r, b);
        DeleteObject(b as HGDIOBJ);
    }
    if d.itemID == u32::MAX {
        return;
    }
    let selected = d.itemState & ODS_SELECTED != 0;
    if selected && let Some(g) = G::new(hdc, (0, 0)) {
        let pill = RECT { left: px(3), top: px(1), right: r.right - px(3), bottom: r.bottom - px(1) };
        g.fill_round(pill, px(7), Brush::line(pill, pal.on_from, pal.on_to, true));
    }
    // SAFETY: the row's text, read into a buffer of its length.
    let text = unsafe {
        let n = SendMessageW(d.hwndItem, LB_GETTEXTLEN, d.itemID as WPARAM, 0);
        if n < 0 {
            String::new()
        } else {
            let mut buf = vec![0u16; n as usize + 1];
            SendMessageW(d.hwndItem, LB_GETTEXT, d.itemID as WPARAM, buf.as_mut_ptr() as LPARAM);
            String::from_utf16_lossy(&buf[..n as usize])
        }
    };
    let t = RECT { left: px(10), right: r.right - px(8), ..r };
    let colour = if selected { WHITE } else { pal.text };
    draw_text(hdc, &text, t, if selected { fonts().semibold } else { fonts().small }, colour, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
}
