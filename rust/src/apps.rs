//! Apps for the Games page: running apps with windows, exe paths, friendly names and icons.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Shell::SHDefExtractIconW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

/// Full exe path of a process, if this user may query it.
pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return None; }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// The exe's "File description" (or product name), e.g. "Cyberpunk 2077"; falls back to the file name.
pub fn friendly_name(path: &str) -> String {
    let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    unsafe {
        let w = wide(path);
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(w.as_ptr(), &mut handle);
        if size == 0 { return stem; }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(w.as_ptr(), 0, size, data.as_mut_ptr() as _) == 0 { return stem; }
        // First language/codepage pair
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let mut langs = vec![];
        if VerQueryValueW(data.as_ptr() as _, wide("\\VarFileInfo\\Translation").as_ptr(), &mut p, &mut len) != 0 && len >= 4 {
            let s = std::slice::from_raw_parts(p as *const u16, (len / 2) as usize);
            for c in s.chunks(2) { if c.len() == 2 { langs.push(format!("{:04x}{:04x}", c[0], c[1])); } }
        }
        langs.extend(["040904b0".to_string(), "040904e4".to_string()]);
        for key in ["FileDescription", "ProductName"] {
            for l in langs.iter() {
                if VerQueryValueW(data.as_ptr() as _, wide(&format!("\\StringFileInfo\\{l}\\{key}")).as_ptr(), &mut p, &mut len) != 0 && len > 1 {
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, len as usize - 1)).trim().to_string();
                    if !s.is_empty() && s.len() < 80 { return s; }
                }
            }
        }
    }
    stem
}

static ICONS: Mutex<Option<HashMap<String, Value>>> = Mutex::new(None);

/// The exe's icon as { w, h, rgba (base64) }, or null. Cached per path.
pub fn icon(path: &str) -> Value {
    let key = path.to_lowercase();
    if let Some(v) = ICONS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).get(&key) { return v.clone(); }
    let v = extract(path, 64).map(|(w, h, px)| json!({ "w": w, "h": h, "rgba": crate::updater::base64(&px) })).unwrap_or(Value::Null);
    ICONS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, v.clone());
    v
}

pub fn extract(path: &str, size: u32) -> Option<(i32, i32, Vec<u8>)> {
    unsafe {
        let mut large: HICON = std::ptr::null_mut();
        let w = wide(path);
        if SHDefExtractIconW(w.as_ptr(), 0, 0, &mut large, std::ptr::null_mut(), size) != 0 || large.is_null() { return None; }
        let mut ii: ICONINFO = std::mem::zeroed();
        let out = (|| {
            if GetIconInfo(large, &mut ii) == 0 || ii.hbmColor.is_null() { return None; }
            let mut bm: BITMAP = std::mem::zeroed();
            GetObjectW(ii.hbmColor as _, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as _);
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            if w <= 0 || h <= 0 || w > 512 { return None; }
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w; bi.bmiHeader.biHeight = -h; bi.bmiHeader.biPlanes = 1; bi.bmiHeader.biBitCount = 32; bi.bmiHeader.biCompression = BI_RGB;
            let dc = GetDC(std::ptr::null_mut());
            let mut px = vec![0u8; (w * h * 4) as usize];
            let got = GetDIBits(dc, ii.hbmColor, 0, h as u32, px.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
            // Icons without an alpha channel: take transparency from the mask.
            let has_alpha = px.chunks(4).any(|c| c[3] != 0);
            if !has_alpha && !ii.hbmMask.is_null() {
                let mut mask = vec![0u8; (w * h * 4) as usize];
                GetDIBits(dc, ii.hbmMask, 0, h as u32, mask.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
                for (c, m) in px.chunks_mut(4).zip(mask.chunks(4)) { c[3] = if m[0] == 0 { 255 } else { 0 }; }
            }
            ReleaseDC(std::ptr::null_mut(), dc);
            if got == 0 { return None; }
            for c in px.chunks_mut(4) { c.swap(0, 2); } // BGRA → RGBA
            Some((w, h, px))
        })();
        if !ii.hbmColor.is_null() { DeleteObject(ii.hbmColor as _); }
        if !ii.hbmMask.is_null() { DeleteObject(ii.hbmMask as _); }
        DestroyIcon(large);
        out
    }
}

const SKIP: [&str; 9] = ["explorer.exe", "applicationframehost.exe", "textinputhost.exe", "shellexperiencehost.exe", "searchhost.exe",
    "startmenuexperiencehost.exe", "lockapp.exe", "systemsettings.exe", "msedgewebview2.exe"];

/// Apps with a visible window right now: [{ exe, path, name, title }], one per exe.
pub fn windows() -> Vec<Value> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let list = &mut *(lp as *mut Vec<(u32, String)>);
        if IsWindowVisible(h) == 0 || !GetWindow(h, GW_OWNER).is_null() { return 1; }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW != 0 { return 1; }
        let mut t = [0u16; 256];
        let n = GetWindowTextW(h, t.as_mut_ptr(), 256);
        if n <= 0 { return 1; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        list.push((pid, String::from_utf16_lossy(&t[..n as usize])));
        1
    }
    let mut list: Vec<(u32, String)> = vec![];
    unsafe { EnumWindows(Some(cb), &mut list as *mut _ as LPARAM); }
    let me = std::process::id();
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for (pid, title) in list {
        if pid == me { continue; }
        let Some(path) = process_path(pid) else { continue };
        let exe = std::path::Path::new(&path).file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        if exe.is_empty() || SKIP.contains(&exe.as_str()) || !seen.insert(exe.clone()) { continue; }
        out.push(json!({ "exe": exe, "path": path, "name": friendly_name(&path), "title": title }));
    }
    out.sort_by(|a, b| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()));
    out
}

/// Path of a running process by exe name (lower case, with .exe).
pub fn find_running(exe: &str) -> Option<String> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE { return None; }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                if String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase() == exe { found = process_path(e.th32ProcessID); if found.is_some() { break; } }
                if Process32NextW(snap, &mut e) == 0 { break; }
            }
        }
        CloseHandle(snap);
        found
    }
}
