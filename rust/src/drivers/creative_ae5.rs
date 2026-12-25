//! Creative Sound BlasterX AE-5 / AE-5 Plus: 5 onboard APA102 LEDs + an ARGB (WS2812B) header,
//! driven through an IOCTL on Creative's own audio driver interface (#GPDHDA).

use super::{hidden_command, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::IO::DeviceIoControl;

const IOCTL: u32 = 0x7777_2400;
const CMD_SIZE: usize = 1044;
const INTERNAL: usize = 5;

struct Ae5 { h: HANDLE, info: Info, inb: Vec<u8>, outb: Vec<u8>, last: Option<Vec<Rgb>>, confirmed: bool }
unsafe impl Send for Ae5 {}

impl Ae5 {
    fn send(&mut self, command: u8, colors: &[Rgb]) {
        let b = &mut self.inb;
        b.iter_mut().for_each(|x| *x = 0);
        let n = colors.len();
        b[0] = command; b[12] = n as u8;
        let len = n * 4; b[16] = (len & 0xFF) as u8; b[17] = (len >> 8) as u8;
        for (i, c) in colors.iter().enumerate() {
            let o = 20 + i * 4;
            if o + 3 >= CMD_SIZE { break; }
            if command == 0x02 { b[o] = c[2]; b[o + 1] = c[0]; b[o + 2] = c[1]; b[o + 3] = 0; } // WS2812B strip: B R G
            else { b[o] = c[0]; b[o + 1] = c[1]; b[o + 2] = c[2]; b[o + 3] = 0xFF; } // APA102 onboard
        }
        let mut ret = 0u32;
        unsafe { DeviceIoControl(self.h, IOCTL, self.inb.as_ptr() as _, CMD_SIZE as u32, self.outb.as_mut_ptr() as _, CMD_SIZE as u32, &mut ret, std::ptr::null_mut()); }
    }
}

impl Device for Ae5 {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.last = Some(colors.to_vec());
        self.confirmed = false;
        self.write_all(colors);
    }
    // Each IOCTL keeps Creative's driver busy for several ms of CPU, so frames go out once (at most 20 a
    // second) and the card's occasionally dropped frame is covered by resending once the colours settle.
    fn idle(&mut self) {
        if !self.confirmed { if let Some(c) = self.last.clone() { self.write_all(&c); } self.confirmed = true; }
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool { if zone != 1 { return false; } self.info.zones[1].leds = count.min(100); self.last = None; true }
    fn close(&mut self) { unsafe { CloseHandle(self.h); } }
}

impl Ae5 {
    fn write_all(&mut self, colors: &[Rgb]) {
        let internal: Vec<Rgb> = (0..INTERNAL).map(|i| colors.get(i).copied().unwrap_or([0, 0, 0])).collect();
        self.send(0x03, &internal);
        let ext = self.info.zones[1].leds;
        if ext > 0 {
            let e: Vec<Rgb> = (0..ext).map(|i| colors.get(INTERNAL + i).copied().unwrap_or([0, 0, 0])).collect();
            self.send(0x02, &e);
        }
    }
}

/// The Creative HD Audio interface path: DeviceClasses\*\##?#HDAUDIO#FUNC_01&VEN_1102&DEV_0011...\#GPDHDA
fn interface_path() -> Option<String> {
    let out = hidden_command("reg.exe").args(["query", "HKLM\\SYSTEM\\CurrentControlSet\\Control\\DeviceClasses", "/s", "/k", "/f", "GPDHDA"]).output().ok()?;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let l = line.trim();
        let up = l.to_uppercase();
        if !up.ends_with("\\#GPDHDA") || !up.contains("VEN_1102&DEV_0011") { continue; }
        let seg = l[..l.len() - "\\#GPDHDA".len()].rsplit('\\').next()?;
        if !seg.starts_with("##?#") { continue; }
        return Some(format!("\\\\?\\{}\\gpdhda", seg[4..].to_lowercase()));
    }
    None
}

/// The AE-5's PCI instance id, if one is present.
fn pci_id() -> Option<String> {
    let out = hidden_command("powershell.exe").args(["-NoProfile", "-Command", "(Get-PnpDevice -PresentOnly | ? InstanceId -match 'PCI\\\\VEN_1102&DEV_0012').InstanceId"]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn detect(_ctx: &Ctx) -> Vec<Detected> {
    let Some(pci) = pci_id() else { return vec![] };
    let plus = pci.to_uppercase().contains("SUBSYS_01911102");
    let Some(path) = interface_path() else { return vec![Detected::Err("Sound BlasterX AE-5 found, but Creative's driver interface is missing (install the Creative AE-5 driver)".into())] };
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    let h = unsafe { CreateFileW(wide.as_ptr(), 0xC000_0000, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
    if h == INVALID_HANDLE_VALUE || h.is_null() { return vec![Detected::Err(format!("AE-5: Could not open Creative driver interface (error {})", unsafe { GetLastError() }))]; }
    vec![Detected::Ok(Box::new(Ae5 {
        h, inb: vec![0; CMD_SIZE], outb: vec![0; CMD_SIZE], last: None, confirmed: true,
        info: Info {
            name: if plus { "Creative Sound BlasterX AE-5 Plus" } else { "Creative Sound BlasterX AE-5" }.into(), vendor: "Creative Labs".into(), kind: "Sound card".into(),
            description: "Creative AE-5 LED controller".into(), location: format!("PCI: {pci}"),
            zones: vec![Zone::fixed("Internal", 1, INTERNAL), Zone::sized("Addressable RGB Header", 0, 0, 100)],
            modes: vec![Mode::direct(0)], min_frame_ms: 50, ..Default::default()
        },
    }))]
}
