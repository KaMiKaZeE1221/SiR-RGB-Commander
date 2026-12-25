//! Screen sampling for the "Screen Ambient" effect: the primary screen shrunk to 64x36 with GDI,
//! then averaged into 16 columns plus a whole-screen average.

use crate::effects::Screen;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

const W: i32 = 64;
const H: i32 = 36;
const COLS: usize = 16;

pub fn sample() -> Option<Screen> {
    unsafe {
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        if sw <= 0 || sh <= 0 { return None; }
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() { return None; }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, W, H);
        let old = SelectObject(mem, bmp as _);
        SetStretchBltMode(mem, HALFTONE);
        let ok = StretchBlt(mem, 0, 0, W, H, screen, 0, 0, sw, sh, SRCCOPY) != 0;
        let mut px = vec![0u8; (W * H * 4) as usize];
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = W; bi.bmiHeader.biHeight = -H; bi.bmiHeader.biPlanes = 1; bi.bmiHeader.biBitCount = 32; bi.bmiHeader.biCompression = BI_RGB;
        SelectObject(mem, old);
        let got = ok && GetDIBits(mem, bmp, 0, H as u32, px.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS) > 0;
        DeleteObject(bmp as _); DeleteDC(mem); ReleaseDC(std::ptr::null_mut(), screen);
        if !got { return None; }
        let mut cols = vec![[0f32; 4]; COLS];
        let mut avg = [0f32; 3];
        for y in 0..H as usize { for x in 0..W as usize {
            let o = (y * W as usize + x) * 4;
            let c = &mut cols[x * COLS / W as usize];
            let (r, g, b) = (px[o + 2] as f32, px[o + 1] as f32, px[o] as f32);
            c[0] += r; c[1] += g; c[2] += b; c[3] += 1.0;
            avg[0] += r; avg[1] += g; avg[2] += b;
        } }
        let n = (W * H) as f32;
        Some(Screen { avg: [avg[0] / n, avg[1] / n, avg[2] / n], cols: cols.iter().map(|c| [c[0] / c[3], c[1] / c[3], c[2] / c[3]]).collect() })
    }
}

/// Developer aid (README screenshots): renders a window into a 32-bit BMP file with PrintWindow.
pub fn capture_window(hwnd: isize, path: &std::path::Path) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    unsafe {
        let h = hwnd as _;
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut r) == 0 { return false; }
        let (w, ht) = (r.right - r.left, r.bottom - r.top);
        let screen = GetDC(std::ptr::null_mut());
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, ht);
        let old = SelectObject(mem, bmp as _);
        let ok = PrintWindow(h, mem, 2 as PRINT_WINDOW_FLAGS) != 0; // PW_RENDERFULLCONTENT
        SelectObject(mem, old);
        let mut px = vec![0u8; (w * ht * 4) as usize];
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w; bi.bmiHeader.biHeight = ht; bi.bmiHeader.biPlanes = 1; bi.bmiHeader.biBitCount = 32; bi.bmiHeader.biCompression = BI_RGB;
        let got = GetDIBits(mem, bmp, 0, ht as u32, px.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS) > 0;
        DeleteObject(bmp as _); DeleteDC(mem); ReleaseDC(std::ptr::null_mut(), screen);
        if !ok || !got { return false; }
        let mut f = vec![];
        let size = 54 + px.len() as u32;
        f.extend_from_slice(b"BM"); f.extend_from_slice(&size.to_le_bytes()); f.extend_from_slice(&[0; 4]); f.extend_from_slice(&54u32.to_le_bytes());
        f.extend_from_slice(&40u32.to_le_bytes()); f.extend_from_slice(&w.to_le_bytes()); f.extend_from_slice(&ht.to_le_bytes());
        f.extend_from_slice(&1u16.to_le_bytes()); f.extend_from_slice(&32u16.to_le_bytes()); f.extend_from_slice(&[0; 24]);
        f.extend_from_slice(&px);
        std::fs::write(path, f).is_ok()
    }
}
