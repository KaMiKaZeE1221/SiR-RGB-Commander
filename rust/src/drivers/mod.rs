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
pub mod gpu_i2c;
pub mod nzxt_hue2;
pub mod thermaltake_psu;
pub mod network;
pub mod roccat;
pub mod logitech_keyboards;
pub mod hyperx_mice;
pub mod hyperx_keyboards;
pub mod corsair_peripheral_v2;
pub mod wooting;
pub mod steelseries;
pub mod hid_lamparray;
pub mod razer;
pub mod corsair_icue_link;
pub mod nollie;
pub mod asrock_polychrome_usb;
pub mod thermaltake_riing;
pub mod nzxt_kraken_x2;
pub mod lian_li_uni_hub;
pub mod lian_li_strimer;
pub mod lian_li_ga2;
pub mod corsair_hydro_platinum;
pub mod amd_wraith_prism;
pub mod razer_extra;
pub mod corsair_void;
pub mod hyperx_mics;
pub mod ducky;
pub mod patriot_viper_mouse;

pub struct Ctx<'a> {
    pub hid: &'a HidApi,
    pub board_name: String,
    /// Addresses typed in Settings when network lights are turned on; None when they are off.
    pub net: Option<NetCfg>,
}

pub struct NetCfg { pub hosts: Vec<String>, pub paired: Vec<Paired> }
#[derive(Clone)]
pub struct Paired { pub ip: String, pub kind: String, pub token: String }

pub type DetectFn = fn(&Ctx) -> Vec<Detected>;

pub const DRIVERS: &[(&str, DetectFn)] = &[
    ("ASUS Aura USB", asus_aura_usb::detect),
    ("MSI GPU (AMD)", msi_gpu_amd::detect),
    ("GPU (NVIDIA / AMD I2C)", gpu_i2c::detect),
    ("Logitech HID++", logitech_hidpp::detect),
    ("Creative AE-5", creative_ae5::detect),
    ("Thermaltake PSU", thermaltake_psu::detect),
    ("HyperX keyboard", hyperx_mkw100::detect),
    ("ASUS Aura keyboard", asus_aura_keyboard::detect),
    ("Corsair Commander Core", corsair_commander_core::detect),
    ("Corsair Lighting Node", corsair_lighting_node::detect),
    ("NZXT Hue 2", nzxt_hue2::detect),
    ("Gigabyte RGB Fusion 2", gigabyte_fusion2::detect),
    ("Network lights", network::detect),
    ("Roccat", roccat::detect),
    ("Logitech keyboards and mice", logitech_keyboards::detect),
    ("HyperX mice and mats", hyperx_mice::detect),
    ("HyperX keyboards", hyperx_keyboards::detect),
    ("Corsair keyboards and mice", corsair_peripheral_v2::detect),
    ("Wooting", wooting::detect),
    ("SteelSeries", steelseries::detect),
    ("Windows Dynamic Lighting", hid_lamparray::detect),
    ("Razer", razer::detect),
    ("Corsair iCUE LINK", corsair_icue_link::detect),
    ("Nollie", nollie::detect),
    ("ASRock Polychrome USB", asrock_polychrome_usb::detect),
    ("Thermaltake Riing", thermaltake_riing::detect),
    ("NZXT Kraken X2", nzxt_kraken_x2::detect),
    ("Lian Li Uni Hub", lian_li_uni_hub::detect),
    ("Lian Li Strimer", lian_li_strimer::detect),
    ("Lian Li Galahad II", lian_li_ga2::detect),
    ("Corsair Hydro Platinum", corsair_hydro_platinum::detect),
    ("AMD Wraith Prism", amd_wraith_prism::detect),
    ("Razer headsets, Hanbo and ARGB", razer_extra::detect),
    ("Corsair Void headsets", corsair_void::detect),
    ("HyperX microphones", hyperx_mics::detect),
    ("Ducky keyboards", ducky::detect),
    ("Patriot Viper mouse", patriot_viper_mouse::detect),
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

/// HID interfaces of one vendor's products, one entry per path. `iface` / `page` of None match any.
pub fn hid_find<'a>(ctx: &'a Ctx, vid: u16, pids: &[u16], iface: Option<i32>, page: Option<u16>) -> Vec<&'a hidapi::DeviceInfo> {
    let mut seen = std::collections::HashSet::new();
    ctx.hid.device_list()
        .filter(|d| d.vendor_id() == vid && (pids.is_empty() || pids.contains(&d.product_id())))
        .filter(|d| iface.map_or(true, |i| d.interface_number() == i) && page.map_or(true, |p| d.usage_page() == p))
        .filter(|d| seen.insert(path_of(d)))
        .collect()
}
/// Writes report id 0 plus `bytes`, padded to `len` bytes in all, then reads the reply (empty if none).
pub fn hid_xfer(dev: &HidDevice, bytes: &[u8], len: usize, read_ms: i32) -> Vec<u8> {
    hid_write(dev, &[&[0u8][..], bytes].concat(), len);
    if read_ms >= 0 { hid_read(dev, read_ms) } else { vec![] }
}
/// True when a HID collection has this usage page / usage and sits on `iface`
/// (Windows reports -1 for devices that have only one interface, which also matches).
pub fn hid_match(d: &hidapi::DeviceInfo, iface: i32, page: u16, usage: u16) -> bool {
    d.usage_page() == page && d.usage() == usage && (d.interface_number() == iface || d.interface_number() < 0)
}
