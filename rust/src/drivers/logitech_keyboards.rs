//! Logitech devices outside the HID++ "Color LED Effects" family (that one lives in logitech_hidpp.rs),
//! from OpenRGB's Logitech controllers. All use 20-byte reports starting 11 FF on the vendor interface.
//!   G213 keyboard (046D:C336): 0C 3A <region 1-5> 01 R G B 02, five regions.
//!   G815 / G813 keyboards (C33F / C232): set up per-key control with 08 3E, 08 1E, 0F 1E … 01 and 0F 1E 01 … 01,
//!     then 10 1F (up to 4 × key R G B, FF ends) or 10 6F (R G B + up to 13 keys of one colour), then 10 7F to show it.
//!   G203 LIGHTSYNC (C092 / C09D): 0E 50 01 03 07 once, then 12 10 01 RGB 02 RGB 03 RGB FF and 12 70 to show it.
//!   G600 mouse (C24A, interface 1, page FF80): feature report F1 R G B 00 00.
//!   G933 headset (0A5B, interface 3, page FF43): 04 CA <zone> takes over, then 04 3A <zone> 01 R G B 02 (logo, strip).
use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::collections::BTreeMap;

const G815_KEYS: [u8; 117] = [0xd2, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0x26, 0x32, 0x28, 0x36, 0x69, 0x68, 0x1b, 0x61, 0x6b, 0x37, 0x1c, 0x11, 0x01, 0x1a, 0x6a, 0x38, 0x1d, 0x17, 0x13, 0x18, 0x39, 0x1e, 0x05, 0x04, 0x03, 0x3a, 0x1f, 0x12, 0x06, 0x16, 0x20, 0x3b, 0x21, 0x14, 0x07, 0x02, 0x29, 0x99, 0x3c, 0x22, 0x19, 0x08, 0x3d, 0x23, 0x15, 0x0a, 0x0e, 0x3e, 0x24, 0x09, 0x0b, 0x0d, 0x0f, 0x0c, 0x33, 0x3f, 0x2a, 0x10, 0x30, 0x34, 0x6e, 0x40, 0x2b, 0x2c, 0x31, 0x35, 0x6f, 0x41, 0x27, 0x2d, 0x2f, 0x6d, 0x62, 0x42, 0x2e, 0x25, 0x6c, 0x43, 0x46, 0x49, 0x4d, 0x44, 0x47, 0x4a, 0x4f, 0x4e, 0x45, 0x48, 0x4b, 0x4c, 0x9e, 0x50, 0x5c, 0x59, 0x56, 0x5f, 0x9b, 0x51, 0x5d, 0x5a, 0x57, 0x9d, 0x52, 0x5e, 0x5b, 0x58, 0x60, 0x9c, 0x53, 0x54, 0x55];

#[derive(Clone, Copy, PartialEq)]
enum K { G213, G815, G203L, G600, G933 }

struct Lg { dev: HidDevice, info: Info, k: K, shown: Vec<Rgb> }

impl Lg {
    fn pkt(&self, body: &[u8]) {
        let mut b = vec![0x11u8, 0xFF];
        b.extend_from_slice(body);
        hid_write(&self.dev, &b, 20);
        let _ = hid_read(&self.dev, 30);
    }
    fn g815_init(&self) {
        self.pkt(&[0x08, 0x3E]);
        self.pkt(&[0x08, 0x1E]);
        let mut b = [0u8; 18]; b[0] = 0x0F; b[1] = 0x1E; b[14] = 0x01; self.pkt(&b);
        b[2] = 0x01; self.pkt(&b);
        let mut one = [0u8; 18]; one[0] = 0x10; one[1] = 0x1F; one[2] = 0x29; one[6] = 0xFF; self.pkt(&one);
        self.pkt(&[0x10, 0x7F]);
    }
}

impl Device for Lg {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) {
        match self.k {
            K::G815 => self.g815_init(),
            K::G203L => self.pkt(&[0x0E, 0x50, 0x01, 0x03, 0x07]),
            K::G933 => for z in 0..2u8 { self.pkt(&[0x04, 0xCA, z]); },
            _ => {}
        }
        self.shown.clear();
    }
    fn set_colors(&mut self, c: &[Rgb]) {
        let g = |i: usize| c.get(i).copied().unwrap_or([0, 0, 0]);
        match self.k {
            K::G213 => {
                for z in 0..5 {
                    if self.shown.get(z) == Some(&g(z)) { continue; }
                    let x = g(z);
                    self.pkt(&[0x0C, 0x3A, z as u8 + 1, 0x01, x[0], x[1], x[2], 0x02]);
                }
            }
            K::G933 => for z in 0..2usize {
                if self.shown.get(z) == Some(&g(z)) { continue; }
                let x = g(z);
                self.pkt(&[0x04, 0x3A, z as u8, 0x01, x[0], x[1], x[2], 0x02]);
            },
            K::G600 => {
                if self.shown.first() == Some(&g(0)) { return; }
                let x = g(0);
                let _ = self.dev.send_feature_report(&[0xF1, x[0], x[1], x[2], 0x00, 0x00, 0x00, 0x00]);
            }
            K::G203L => {
                if self.shown.len() == 3 && self.shown[..] == [g(0), g(1), g(2)] { return; }
                let (a, b, d) = (g(0), g(1), g(2));
                for _ in 0..2 {
                    self.pkt(&[0x12, 0x10, 0x01, a[0], a[1], a[2], 0x02, b[0], b[1], b[2], 0x03, d[0], d[1], d[2], 0xFF]);
                    self.pkt(&[0x12, 0x70]);
                }
            }
            K::G815 => {
                let mut by_color: BTreeMap<Rgb, Vec<u8>> = BTreeMap::new();
                for (i, &code) in G815_KEYS.iter().enumerate() {
                    if self.shown.get(i) == Some(&g(i)) { continue; }
                    by_color.entry(g(i)).or_default().push(code);
                }
                if by_color.is_empty() { return; }
                let mut little: Vec<u8> = vec![];
                for (col, keys) in &by_color {
                    if keys.len() > 4 {
                        for chunk in keys.chunks(13) {
                            let mut b = vec![0x10, 0x6F, col[0], col[1], col[2]];
                            b.extend_from_slice(chunk);
                            if chunk.len() < 13 { b.push(0xFF); }
                            self.pkt(&b);
                        }
                    } else {
                        for &k in keys {
                            little.extend([k, col[0], col[1], col[2]]);
                            if little.len() == 16 { let mut b = vec![0x10, 0x1F]; b.extend_from_slice(&little); self.pkt(&b); little.clear(); }
                        }
                    }
                }
                if !little.is_empty() { let mut b = vec![0x10, 0x1F]; b.extend_from_slice(&little); b.push(0xFF); self.pkt(&b); }
                self.pkt(&[0x10, 0x7F]);
            }
        }
        self.shown = (0..c.len()).map(g).collect();
    }
}

// pid, name, kind, interface, usage page, usage (0 = any)
const MODELS: &[(u16, &str, K, i32, u16, u16)] = &[
    (0xC336, "Logitech G213", K::G213, 1, 0xFF43, 0x0602),
    (0xC33F, "Logitech G815", K::G815, 1, 0xFF43, 0), (0xC232, "Logitech G813", K::G815, 1, 0xFF43, 0),
    (0xC092, "Logitech G203 LIGHTSYNC", K::G203L, 1, 0xFF00, 2), (0xC09D, "Logitech G203 LIGHTSYNC", K::G203L, 1, 0xFF00, 2),
    (0xC24A, "Logitech G600", K::G600, 1, 0xFF80, 0),
    (0x0A5B, "Logitech G933", K::G933, 3, 0xFF43, 0x0202),
];

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for &(pid, name, k, iface, page, usage) in MODELS {
        let Some(d) = ctx.hid.device_list().find(|d| d.vendor_id() == 0x046D && d.product_id() == pid && d.interface_number() == iface
            && d.usage_page() == page && (usage == 0 || d.usage() == usage)) else { continue };
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                let (kind, zones) = match k {
                    K::G213 => ("Keyboard", vec![Zone::fixed("Keyboard regions", 1, 5)]),
                    K::G815 => ("Keyboard", vec![Zone::fixed("Keyboard (left to right)", 1, G815_KEYS.len())]),
                    K::G203L => ("Mouse", vec![Zone::fixed("LEDs", 1, 3)]),
                    K::G600 => ("Mouse", vec![Zone::fixed("Side", 0, 1)]),
                    K::G933 => ("Headset", vec![Zone::fixed("Logo", 0, 1), Zone::fixed("LED Strip", 0, 1)]),
                };
                out.push(Detected::Ok(Box::new(Lg { dev, k, shown: vec![], info: Info {
                    name: name.into(), vendor: "Logitech".into(), kind: kind.into(), description: name.into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones, modes: vec![Mode::direct(-1)], min_frame_ms: if k == K::G815 { 40 } else { 33 }, ..Default::default()
                } })));
            }
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close G HUB first)"))),
        }
    }
    out
}
