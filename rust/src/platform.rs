//! Single instance: a named mutex owns the app, and two named events let a second launch ask the running copy
//! to show its window (or, from the installer's `--quit`, to exit).

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForMultipleObjects, EVENT_MODIFY_STATE};

const MUTEX: &str = "Local\\SiR.RGBCommander.Instance";
const SHOW: &str = "Local\\SiR.RGBCommander.Show";
const QUIT: &str = "Local\\SiR.RGBCommander.Quit";

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

pub enum Signal { Show, Quit }

pub struct InstanceGuard { mutex: HANDLE, show: HANDLE, quit: HANDLE }
unsafe impl Send for InstanceGuard {}
unsafe impl Sync for InstanceGuard {}

impl InstanceGuard {
    /// None when another copy is already running.
    pub fn acquire() -> Option<Self> {
        unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 0, wide(MUTEX).as_ptr());
            if mutex.is_null() { return None; }
            if GetLastError() == ERROR_ALREADY_EXISTS { CloseHandle(mutex); return None; }
            let show = CreateEventW(std::ptr::null(), 0, 0, wide(SHOW).as_ptr());
            let quit = CreateEventW(std::ptr::null(), 0, 0, wide(QUIT).as_ptr());
            Some(Self { mutex, show, quit })
        }
    }
    /// Waits up to `ms` for a request from another launch.
    pub fn wait(&self, ms: u32) -> Option<Signal> {
        if self.show.is_null() || self.quit.is_null() { std::thread::sleep(std::time::Duration::from_millis(ms as u64)); return None; }
        let handles = [self.show, self.quit];
        let r = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, ms) };
        if r == WAIT_OBJECT_0 { Some(Signal::Show) } else if r == WAIT_OBJECT_0 + 1 { Some(Signal::Quit) } else { None }
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) { unsafe { for h in [self.show, self.quit, self.mutex] { if !h.is_null() { CloseHandle(h); } } } }
}

fn signal(name: &str) -> bool {
    unsafe {
        let h = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
        if h.is_null() { return false; }
        let ok = SetEvent(h) != 0;
        CloseHandle(h);
        ok
    }
}
pub fn signal_existing_show() -> bool { signal(SHOW) }
pub fn signal_existing_quit() -> bool { signal(QUIT) }
