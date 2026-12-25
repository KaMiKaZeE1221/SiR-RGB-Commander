//! Built-in device drivers. To support a new device, add a module with
//! `detect(&Ctx) -> Vec<Detected>` and list it in `DRIVERS`.

use crate::device::Detected;
use hidapi::{HidApi, HidDevice};

pub mod asus_aura_keyboard;
pub mod asus_aura_usb;
pub mod coolermaster_argb;
pub mod coolermaster_argb_gen2;
pub mod coolermaster_gpu;
pub mod coolermaster_keyboard;
mod coolermaster_keyboard_tables;
pub mod coolermaster_monitor;
pub mod coolermaster_mouse;
pub mod coolermaster_rgb;
pub mod corsair_commander_core;
pub mod corsair_lighting_node;
pub mod creative_ae5;
pub mod gigabyte_fusion2;
pub mod hyperx_mkw100;
pub mod logitech_hidpp;
pub mod msi_gpu_amd;
pub mod nzxt_hue2;
pub mod thermaltake_psu;

pub struct Ctx<'a> {
    pub hid: &'a HidApi,
    pub board_name: String,
}

pub type DetectFn = fn(&Ctx) -> Vec<Detected>;

pub const DRIVERS: &[(&str, DetectFn)] = &[
    ("ASUS Aura USB", asus_aura_usb::detect),
    ("MSI GPU (AMD)", msi_gpu_amd::detect),
    ("Logitech HID++", logitech_hidpp::detect),
    ("Creative AE-5", creative_ae5::detect),
    ("Thermaltake PSU", thermaltake_psu::detect),
    ("HyperX keyboard", hyperx_mkw100::detect),
    ("ASUS Aura keyboard", asus_aura_keyboard::detect),
    ("Corsair Commander Core", corsair_commander_core::detect),
    ("Corsair Lighting Node", corsair_lighting_node::detect),
    ("NZXT Hue 2", nzxt_hue2::detect),
    ("Gigabyte RGB Fusion 2", gigabyte_fusion2::detect),
    ("Cooler Master ARGB", coolermaster_argb::detect),
    ("Cooler Master ARGB Gen 2", coolermaster_argb_gen2::detect),
    ("Cooler Master RGB", coolermaster_rgb::detect),
    ("Cooler Master keyboard", coolermaster_keyboard::detect),
    ("Cooler Master mouse / mat", coolermaster_mouse::detect),
    ("Cooler Master GPU", coolermaster_gpu::detect),
    ("Cooler Master monitor / desk", coolermaster_monitor::detect),
];

/// Motherboard model from the registry (used as the Aura controller's name).
pub fn board_name() -> String {
    reg_query("HKLM\\HARDWARE\\DESCRIPTION\\System\\BIOS", "BaseBoardProduct").map(|b| format!("ASUS {b}")).unwrap_or_else(|| "ASUS Aura Motherboard".into())
}

pub fn reg_query(key: &str, value: &str) -> Option<String> {
    let out = hidden_command("reg.exe").args(["query", key, "/v", value]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().find_map(|l| {
        let l = l.trim();
        l.strip_prefix(value).and_then(|r| r.trim_start().strip_prefix("REG_SZ")).map(|v| v.trim().to_string())
    })
}

/// A console program started without flashing a window.
pub fn hidden_command(exe: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new(exe);
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

// ------------------------------------------------------------------ HID helpers
/// Reads one input report (without report id when the device has none); empty when nothing arrived.
pub fn hid_read(dev: &HidDevice, ms: i32) -> Vec<u8> {
    let mut b = [0u8; 1100];
    match dev.read_timeout(&mut b, ms) { Ok(n) => b[..n].to_vec(), Err(_) => vec![] }
}
pub fn hid_drain(dev: &HidDevice, max: usize) { for _ in 0..max { if hid_read(dev, 0).is_empty() { break; } } }
/// Writes a report padded with zeros to `len` bytes (first byte is the report id).
pub fn hid_write(dev: &HidDevice, bytes: &[u8], len: usize) {
    let mut b = vec![0u8; len.max(bytes.len())];
    b[..bytes.len()].copy_from_slice(bytes);
    let _ = dev.write(&b);
}
pub fn path_of(info: &hidapi::DeviceInfo) -> String { info.path().to_string_lossy().into_owned() }
/// True when a HID collection has this usage page / usage and sits on `iface`
/// (Windows reports -1 for devices that have only one interface, which also matches).
pub fn hid_match(d: &hidapi::DeviceInfo, iface: i32, page: u16, usage: u16) -> bool {
    d.usage_page() == page && d.usage() == usage && (d.interface_number() == iface || d.interface_number() < 0)
}
