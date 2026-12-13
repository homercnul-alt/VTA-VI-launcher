//! The launcher's light or dark palette (`theme=dark` or `light` in the ini; unset, the Windows
//! app theme of Settings > Personalization > Colors): the dark title bar through DWM
//! (`DWMWA_USE_IMMERSIVE_DARK_MODE`) and the lists' scroll bars with Windows' `DarkMode_Explorer`
//! theme. The rest of the drawing is `skin`'s.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::Controls::SetWindowTheme;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetClassNameW};

static DARK: AtomicBool = AtomicBool::new(false);

/// `DWMWA_USE_IMMERSIVE_DARK_MODE` (Windows 10 20H1 and later).
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The ini's `theme=` (`dark`, `light`; anything else: Windows' app theme).
pub fn init(setting: Option<&str>) {
    let dark = match setting.map(str::trim) {
        Some(s) if s.eq_ignore_ascii_case("dark") => true,
        Some(s) if s.eq_ignore_ascii_case("light") => false,
        _ => windows_apps_dark(),
    };
    DARK.store(dark, Relaxed);
}

pub fn dark() -> bool {
    DARK.load(Relaxed)
}

pub fn set_dark(on: bool) {
    DARK.store(on, Relaxed);
}

/// The ini's value for the current look.
pub fn setting() -> &'static str {
    if dark() { "dark" } else { "light" }
}

/// Whether Windows' apps are set to dark (`AppsUseLightTheme` 0).
fn windows_apps_dark() -> bool {
    let (key, value) = (w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w("AppsUseLightTheme"));
    let mut data = 1u32;
    let mut len = 4u32;
    // SAFETY: a DWORD read into a local of that size.
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut len,
        )
    } == 0;
    ok && data == 0
}

/// Gives `hwnd` (a top-level window of ours) and its controls the current look.
pub fn apply(hwnd: HWND) {
    let on: i32 = dark().into();
    // SAFETY: our own window; the callback only restyles its children.
    unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&on as *const i32).cast(), 4);
        EnumChildWindows(hwnd, Some(restyle), LPARAM::from(dark()));
        RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
    }
}

/// `SetWindowTheme` with `name` (`None`: the control's default theme back).
fn set_theme(h: HWND, name: Option<&str>, list: Option<&str>) {
    let (n, l) = (name.map(w), list.map(w));
    let p = |v: &Option<Vec<u16>>| v.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
    // SAFETY: a control of ours; the strings live through the call.
    unsafe { SetWindowTheme(h, p(&n), p(&l)) };
}

unsafe extern "system" fn restyle(h: HWND, dark: LPARAM) -> i32 {
    let mut class = [0u16; 32];
    // SAFETY: a child window handed by EnumChildWindows; the buffer's length given.
    let len = unsafe { GetClassNameW(h, class.as_mut_ptr(), class.len() as i32) };
    if String::from_utf16_lossy(&class[..len.max(0) as usize]).eq_ignore_ascii_case("listbox") {
        set_theme(h, (dark != 0).then_some("DarkMode_Explorer"), None);
    }
    1
}
