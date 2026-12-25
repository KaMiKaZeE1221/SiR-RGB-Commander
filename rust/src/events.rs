//! Windows notifications the lighting reacts to: session lock/unlock, display off/on, sleep/resume, and
//! HID devices arriving or leaving. A hidden window on its own thread receives them; nothing is polled.
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{RegisterPowerSettingNotification, POWERBROADCAST_SETTING};
use windows_sys::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows_sys::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Debug, Clone)]
pub enum Event { Locked(bool), DisplayOn(bool), Suspending, Resumed, Device { arrived: bool, name: String } }

static mut HANDLER: Option<Box<dyn Fn(Event) + Send>> = None;

const HID_GUID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ev = match msg {
        WM_WTSSESSION_CHANGE => match wp as u32 { WTS_SESSION_LOCK => Some(Event::Locked(true)), WTS_SESSION_UNLOCK => Some(Event::Locked(false)), _ => None },
        WM_POWERBROADCAST => match wp as u32 {
            PBT_APMSUSPEND => Some(Event::Suspending),
            PBT_APMRESUMEAUTOMATIC => Some(Event::Resumed),
            PBT_POWERSETTINGCHANGE if lp != 0 => {
                let s = &*(lp as *const POWERBROADCAST_SETTING);
                let (a, b) = (&s.PowerSetting, &GUID_CONSOLE_DISPLAY_STATE);
                if (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4) && s.DataLength >= 1 {
                    // 0 = off, 1 = on, 2 = dimmed (counts as on)
                    Some(Event::DisplayOn(s.Data[0] != 0))
                } else { None }
            }
            _ => None,
        },
        WM_DEVICECHANGE if (wp as u32 == DBT_DEVICEARRIVAL || wp as u32 == DBT_DEVICEREMOVECOMPLETE) && lp != 0 => {
            let hdr = &*(lp as *const DEV_BROADCAST_HDR);
            if hdr.dbch_devicetype == DBT_DEVTYP_DEVICEINTERFACE {
                let d = lp as *const DEV_BROADCAST_DEVICEINTERFACE_W;
                let p = std::ptr::addr_of!((*d).dbcc_name) as *const u16;
                let mut n = 0; while *p.add(n) != 0 && n < 1024 { n += 1; }
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                Some(Event::Device { arrived: wp as u32 == DBT_DEVICEARRIVAL, name })
            } else { None }
        }
        _ => None,
    };
    if let Some(e) = ev {
        #[allow(static_mut_refs)]
        if let Some(f) = HANDLER.as_ref() { f(e); }
        if msg == WM_POWERBROADCAST { return 1; }
    }
    DefWindowProcW(h, msg, wp, lp)
}

pub fn start(handler: impl Fn(Event) + Send + 'static) {
    std::thread::Builder::new().name("windows events".into()).spawn(move || unsafe {
        HANDLER = Some(Box::new(handler));
        let class: Vec<u16> = "SiRRGBCommanderEvents\0".encode_utf16().collect();
        let inst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&wc);
        // A hidden top-level window (message-only windows don't get power and device broadcasts).
        let h = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        if h.is_null() { crate::applog::log("events: could not create the notification window"); return; }
        let a = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        crate::applog::log(&format!("events: window {:?}, session notifications {}", h, a != 0));
        RegisterPowerSettingNotification(h as _, &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        let mut f: DEV_BROADCAST_DEVICEINTERFACE_W = std::mem::zeroed();
        f.dbcc_size = std::mem::size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
        f.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
        f.dbcc_classguid = HID_GUID;
        RegisterDeviceNotificationW(h as _, &f as *const _ as _, DEVICE_NOTIFY_WINDOW_HANDLE);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
    }).expect("spawn events thread");
}
