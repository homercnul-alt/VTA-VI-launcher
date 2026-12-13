//! The picture at the top of the window and the window's icon: `VTA VI.png` beside the
//! launcher if there is one, else the one built in (`logo.png`), decoded and scaled by GDI+.

use std::path::PathBuf;
use windows_sys::Win32::Graphics::Gdi::HBITMAP;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

const BUILT_IN: &[u8] = include_bytes!("../logo.png");
/// `PixelFormat32bppARGB` (GDI+'s `GdiPlusPixelFormats.h`).
const ARGB: i32 = 0x0026_200A;

fn w(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// The picture's file: the player's beside the launcher, else the built-in one written to the
/// temporary folder.
fn file() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.with_file_name("VTA VI.png");
    if beside.is_file() {
        return Some(beside);
    }
    let tmp = std::env::temp_dir().join("vta-vi");
    std::fs::create_dir_all(&tmp).ok()?;
    let path = tmp.join("logo.png");
    if std::fs::read(&path).ok().as_deref() != Some(BUILT_IN) {
        std::fs::write(&path, BUILT_IN).ok()?;
    }
    Some(path)
}

/// The picture fitted in `max_w` x `max_h` pixels (its proportions kept) on the colour `bg`
/// (0xAARRGGBB), as a bitmap, and the picture as an icon. `None` if GDI+ cannot read it.
pub fn load(max_w: i32, max_h: i32, bg: u32) -> Option<(HBITMAP, HICON, i32, i32)> {
    let path = w(file()?.as_os_str());
    // SAFETY: GDI+ started once for the process; every object made here is let go here except
    // the bitmap and icon handed back, which the window keeps for its life.
    unsafe {
        let mut token = 0usize;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) != Ok {
            return None;
        }
        let mut src: *mut GpBitmap = std::ptr::null_mut();
        if GdipCreateBitmapFromFile(path.as_ptr(), &mut src) != Ok || src.is_null() {
            return None;
        }
        let (mut iw, mut ih) = (0u32, 0u32);
        GdipGetImageWidth(src.cast(), &mut iw);
        GdipGetImageHeight(src.cast(), &mut ih);
        if iw == 0 || ih == 0 {
            GdipDisposeImage(src.cast());
            return None;
        }
        // The picture's own white background taken away: it sits on the window's colours.
        clear_white_edges(src, iw, ih);
        let k = (max_w as f32 / iw as f32).min(max_h as f32 / ih as f32);
        let (dw, dh) = (((iw as f32 * k).round() as i32).max(1), ((ih as f32 * k).round() as i32).max(1));
        let mut dst: *mut GpBitmap = std::ptr::null_mut();
        if GdipCreateBitmapFromScan0(dw, dh, 0, ARGB, std::ptr::null(), &mut dst) != Ok || dst.is_null() {
            GdipDisposeImage(src.cast());
            return None;
        }
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        GdipGetImageGraphicsContext(dst.cast(), &mut g);
        if !g.is_null() {
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipGraphicsClear(g, bg);
            GdipDrawImageRectI(g, src.cast(), 0, 0, dw, dh);
            GdipDeleteGraphics(g);
        }
        let mut bitmap: HBITMAP = std::ptr::null_mut();
        GdipCreateHBITMAPFromBitmap(dst, &mut bitmap, bg);
        let mut icon: HICON = std::ptr::null_mut();
        GdipCreateHICONFromBitmap(src, &mut icon);
        GdipDisposeImage(dst.cast());
        GdipDisposeImage(src.cast());
        (!bitmap.is_null()).then_some((bitmap, icon, dw, dh))
    }
}

/// On a dark window: the picture's white background (the near-white pixels joined to its edges)
/// made see-through, so the picture sits on the window's colour; white inside it (its letters)
/// stays.
unsafe fn clear_white_edges(src: *mut GpBitmap, iw: u32, ih: u32) {
    let rect = Rect { X: 0, Y: 0, Width: iw as i32, Height: ih as i32 };
    // SAFETY: the bitmap's own pixels, locked for the walk and let go after it; every index
    // stays inside the locked rectangle.
    unsafe {
        let mut data: BitmapData = std::mem::zeroed();
        if GdipBitmapLockBits(src, &rect, (ImageLockModeRead | ImageLockModeWrite) as u32, ARGB, &mut data) != Ok {
            return;
        }
        let (w, h) = (iw as usize, ih as usize);
        let (base, stride) = (data.Scan0 as *mut u8, data.Stride as isize);
        let px = |x: usize, y: usize| base.offset(y as isize * stride + x as isize * 4) as *mut u32;
        let whiteish = |p: u32| (p & 0xFF) >= 235 && (p >> 8 & 0xFF) >= 235 && (p >> 16 & 0xFF) >= 235;
        let mut seen = vec![false; w * h];
        let mut stack: Vec<(usize, usize)> = Vec::with_capacity(2 * (w + h));
        for x in 0..w {
            stack.extend([(x, 0), (x, h - 1)]);
        }
        for y in 0..h {
            stack.extend([(0, y), (w - 1, y)]);
        }
        while let Some((x, y)) = stack.pop() {
            let i = y * w + x;
            if seen[i] {
                continue;
            }
            seen[i] = true;
            let p = px(x, y);
            if !whiteish(*p) {
                continue;
            }
            *p = 0;
            if x > 0 {
                stack.push((x - 1, y));
            }
            if x + 1 < w {
                stack.push((x + 1, y));
            }
            if y > 0 {
                stack.push((x, y - 1));
            }
            if y + 1 < h {
                stack.push((x, y + 1));
            }
        }
        GdipBitmapUnlockBits(src, &mut data);
    }
}
