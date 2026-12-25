//! Cheap system checks for the automation features (game profiles, gaming mode, schedule).
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};

/// Lower-case exe names (with .exe) of every running process.
pub fn running_exes() -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE { return names; }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                names.insert(String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase());
                if Process32NextW(snap, &mut e) == 0 { break; }
            }
        }
        CloseHandle(snap);
    }
    names
}

/// Normalises a user-typed app name ("Game", "game.exe", "C:\...\Game.exe") to "game.exe".
pub fn exe_key(s: &str) -> String {
    let n = s.trim().rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    if n.is_empty() || n.ends_with(".exe") { n } else { format!("{n}.exe") }
}

/// True when the foreground window covers its whole monitor (a fullscreen or borderless game or video),
/// and it isn't the desktop or this app.
pub fn fullscreen_app_in_front() -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() { return false; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == std::process::id() { return false; }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(h, cls.as_mut_ptr(), 64) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&cls.as_str()) { return false; }
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut r) == 0 { return false; }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 { return false; }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// Minutes since local midnight.
pub fn local_minutes() -> u32 {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    t.wHour as u32 * 60 + t.wMinute as u32
}

/// Day of the week, 0 = Sunday.
pub fn local_weekday() -> u32 {
    let mut t = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    unsafe { GetLocalTime(&mut t) };
    t.wDayOfWeek as u32
}

/// Whether the schedule is on now: inside [from, to) and on one of `days` (0 = Sunday). The part of a
/// window that runs past midnight belongs to the day it started on.
pub fn schedule_active(now: u32, weekday: u32, from: u32, to: u32, days: &[u32]) -> bool {
    if !in_window(now, from, to) { return false; }
    let start_day = if from > to && now < to { (weekday + 6) % 7 } else { weekday };
    days.is_empty() || days.contains(&start_day)
}

/// "HH:MM" → minutes since midnight.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Whether `now` falls in [from, to), wrapping past midnight (23:00–07:00).
pub fn in_window(now: u32, from: u32, to: u32) -> bool {
    if from == to { false } else if from < to { now >= from && now < to } else { now >= from || now < to }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedule_window() {
        let (f, t) = (parse_hhmm("23:00").unwrap(), parse_hhmm("07:00").unwrap());
        assert!(in_window(23 * 60 + 30, f, t) && in_window(60, f, t) && !in_window(12 * 60, f, t) && !in_window(7 * 60, f, t));
        assert!(in_window(9 * 60, 8 * 60, 17 * 60) && !in_window(18 * 60, 8 * 60, 17 * 60));
        assert_eq!(exe_key("C:\\Games\\Cyber.EXE"), "cyber.exe");
        assert_eq!(exe_key("valorant"), "valorant.exe");
        // Friday 23:00 → Saturday 07:00 runs only on Friday night when days = [5]
        assert!(schedule_active(23 * 60 + 5, 5, f, t, &[5]) && schedule_active(60, 6, f, t, &[5]) && !schedule_active(60, 5, f, t, &[5]));
    }
}
