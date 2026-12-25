//! HyperX keyboards, from OpenRGB's HyperX keyboard controllers (USB HID 0951:xxxx and HP-branded 03F0:xxxx).
//!   Alloy Origins / Origins 60 / 65 / Alloy Elite 2: feature report 04 F2 … then 16 × (81 R G B) per report,
//!     with blank slots at fixed positions (9 reports, 5 on the 60 / 65).
//!   Alloy Origins Core: 380-byte G / R / B planes sent as A2 <seq> 00 <len> … (60 bytes a report), re-sent often
//!     or the board falls back to its profile; brightness A7 00 00 01 <level>.
//!   Origins 2 65 / Eve 1800: report 44 01 04 00, then 44 02 <seq> 00 + 20 × RGB.
//! LEDs are listed left to right (column by column) so sweeping effects cross the keyboard.
use super::{hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

const ORIGINS: [u8; 107] = [0, 1, 2, 3, 4, 5, 7, 6, 11, 12, 13, 8, 9, 10, 17, 18, 19, 14, 15, 16, 23, 24, 20, 21, 22, 28, 29, 25, 26, 27, 35, 34, 40, 30, 31, 32, 33, 39, 45, 36, 37, 44, 51, 41, 42, 38, 50, 56, 46, 47, 43, 52, 53, 48, 55, 62, 57, 58, 54, 49, 61, 66, 63, 64, 59, 60, 65, 71, 67, 68, 69, 70, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106];
const O60: [u8; 71] = [1, 16, 30, 44, 58, 2, 17, 31, 59, 3, 18, 32, 46, 60, 4, 19, 33, 47, 61, 5, 20, 34, 48, 6, 21, 35, 49, 7, 22, 36, 50, 62, 8, 23, 37, 51, 9, 24, 38, 52, 10, 25, 39, 53, 63, 11, 26, 40, 54, 64, 12, 27, 41, 55, 65, 13, 28, 66, 15, 29, 43, 57, 70, 0, 14, 42, 45, 56, 67, 68, 69];
const O65: [u8; 77] = [1, 16, 30, 44, 58, 2, 17, 31, 59, 3, 18, 32, 46, 60, 4, 19, 33, 47, 61, 5, 20, 34, 48, 6, 21, 35, 49, 7, 22, 36, 50, 62, 8, 23, 37, 51, 9, 24, 38, 52, 10, 25, 39, 53, 63, 11, 26, 40, 54, 64, 12, 27, 41, 55, 68, 13, 28, 57, 74, 15, 29, 43, 73, 75, 69, 70, 71, 72, 76, 0, 14, 42, 45, 56, 65, 66, 67];
const ELITE2: [u8; 128] = [110, 0, 1, 2, 3, 4, 5, 111, 12, 7, 6, 11, 112, 18, 13, 8, 9, 17, 113, 23, 19, 14, 15, 10, 28, 24, 20, 21, 16, 114, 29, 25, 26, 22, 115, 34, 35, 30, 31, 27, 116, 39, 40, 36, 37, 32, 33, 44, 45, 41, 42, 38, 117, 50, 51, 46, 47, 43, 118, 56, 57, 52, 53, 48, 119, 62, 63, 58, 59, 54, 49, 120, 66, 67, 64, 65, 60, 61, 70, 71, 68, 69, 74, 55, 121, 72, 73, 75, 122, 76, 77, 78, 79, 104, 123, 80, 81, 82, 83, 84, 107, 85, 86, 87, 88, 108, 124, 89, 90, 91, 92, 93, 98, 125, 94, 95, 96, 97, 126, 99, 100, 101, 102, 103, 127, 105, 106, 109];
const O2_65: [u8; 74] = [0, 15, 30, 45, 60, 1, 16, 31, 61, 62, 2, 17, 32, 46, 63, 3, 18, 33, 47, 65, 4, 19, 34, 48, 5, 20, 35, 49, 6, 21, 36, 50, 66, 7, 22, 37, 51, 8, 23, 38, 52, 9, 24, 39, 53, 68, 10, 25, 40, 54, 69, 11, 26, 41, 55, 70, 12, 27, 42, 56, 71, 13, 43, 57, 72, 14, 29, 44, 59, 73, 28, 58, 64, 67];

const CORE_VALUES: [u8; 89] = [
    0, 1, 2, 3, 4, 5, 6, 7, 48, 49, 50, 51, 52, 53, 54, 55, 8, 9, 10, 11, 12, 13, 14, 15, 16, 56, 57, 58, 59, 60, 61, 62, 63,
    17, 18, 19, 20, 21, 22, 23, 24, 64, 65, 66, 67, 68, 69, 70, 71, 72, 25, 26, 27, 28, 29, 30, 31, 32, 73, 74, 75, 76, 77, 78,
    33, 34, 35, 36, 37, 38, 39, 40, 79, 80, 81, 82, 84, 85, 41, 42, 43, 45, 86, 87, 88, 89, 90, 91, 92,
];
const ORIGINS_SKIP: [usize; 19] = [23, 29, 41, 47, 59, 70, 71, 87, 88, 93, 99, 100, 102, 108, 113, 114, 120, 123, 124];
const ELITE2_SKIP: [usize; 16] = [23, 29, 41, 47, 70, 71, 76, 77, 87, 88, 93, 99, 100, 102, 108, 113];

#[derive(Clone, Copy, PartialEq)]
enum K { Origins, O60, O65, Elite2, Core, O2_65, Eve }

struct Hx { dev: HidDevice, info: Info, k: K, last: Option<Vec<Rgb>>, core_buf: Vec<u8>, sent: Instant }

impl Hx {
    fn order(&self) -> &'static [u8] {
        match self.k { K::Origins => &ORIGINS, K::O60 => &O60, K::O65 => &O65, K::Elite2 => &ELITE2, K::Core => &CORE_VALUES, K::O2_65 => &O2_65, K::Eve => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9] }
    }
    fn feature(&self, b: &[u8]) { let mut v = vec![0u8; 65]; v[1..1 + b.len()].copy_from_slice(b); let _ = self.dev.send_feature_report(&v); }
    fn quad_packets(&self, slots: &[Rgb], packets: usize, init9: u8) {
        self.feature(&[0x04, 0xF2, 0, 0, 0, 0, 0, init9]);
        for p in 0..packets {
            let chunk = slots.get(p * 16..((p + 1) * 16).min(slots.len())).unwrap_or(&[]);
            let mut b = vec![];
            if chunk.is_empty() { b.extend([0x81, 0, 0, 0]); }
            for c in chunk { b.push(0x81); b.extend_from_slice(c); }
            self.feature(&b);
        }
    }
    fn core_send(&mut self) {
        let mut seq = 0u8;
        for chunk in self.core_buf.chunks(60) {
            let mut b = vec![0u8, 0xA2, seq, 0, chunk.len() as u8];
            b.extend_from_slice(chunk);
            let len = b.len();
            hid_write(&self.dev, &b, len);
            seq += 1;
        }
        self.sent = Instant::now();
    }
}

fn with_blanks(colors: &[Rgb], skip: &[usize]) -> Vec<Rgb> {
    let mut v = colors.to_vec();
    for &s in skip { if s <= v.len() { v.insert(s, [0, 0, 0]); } }
    v
}

impl Device for Hx {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) {
        match self.k {
            K::Core => hid_write(&self.dev, &[0x00, 0xA7, 0x00, 0x00, 0x01, 0xFF], 65),
            K::Eve => hid_write(&self.dev, &[0x40, 0x01, 0x00, 0x00, 0x64], 65),
            _ => {}
        }
        self.last = None;
    }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let order = self.order();
        let n = order.iter().map(|x| *x as usize + 1).max().unwrap_or(0);
        let mut slots = vec![[0u8; 3]; n];
        for (i, &s) in order.iter().enumerate() { if let Some(c) = colors.get(i) { slots[s as usize] = *c; } }
        match self.k {
            K::Origins => self.quad_packets(&with_blanks(&slots, &ORIGINS_SKIP), 9, 0x09),
            K::O60 | K::O65 => self.quad_packets(&slots, 5, 0x05),
            K::Elite2 => self.quad_packets(&with_blanks(&slots, &ELITE2_SKIP), 9, 0x00),
            K::Core => {
                let mut buf = vec![0u8; 380];
                for (v, c) in slots.iter().enumerate().take(94) {
                    let pos = (v / 12) * 48 + ((v / 6) & 1) * 8 + v % 6;
                    if pos + 32 < buf.len() { buf[pos] = c[1]; buf[pos + 16] = c[0]; buf[pos + 32] = c[2]; }
                }
                self.core_buf = buf;
                self.core_send();
            }
            K::O2_65 | K::Eve => {
                hid_write(&self.dev, &[0x44, 0x01, 0x04, 0x00], 65);
                let packets = if self.k == K::Eve { 1 } else { 4 };
                for p in 0..packets {
                    let chunk = slots.get(p * 20..((p + 1) * 20).min(slots.len())).unwrap_or(&[]);
                    let mut b = vec![0x44, 0x02, p as u8, 0x00];
                    if chunk.is_empty() { b.extend([0, 0, 0]); }
                    for c in chunk { b.extend_from_slice(c); }
                    hid_write(&self.dev, &b, 65);
                }
            }
        }
        self.last = Some(colors.to_vec());
    }
    fn idle(&mut self) { if self.k == K::Core && !self.core_buf.is_empty() && self.sent.elapsed() > Duration::from_millis(900) { self.core_send(); } }
}

// vid, pid, name, kind, preferred interface, fallback interface
const MODELS: &[(u16, u16, &str, K, i32, i32)] = &[
    (0x0951, 0x16E5, "HyperX Alloy Origins", K::Origins, 3, 0), (0x03F0, 0x0591, "HyperX Alloy Origins", K::Origins, 3, 0),
    (0x0951, 0x1734, "HyperX Alloy Origins 60", K::O60, 3, 0), (0x03F0, 0x0C8E, "HyperX Alloy Origins 60", K::O60, 3, 0),
    (0x03F0, 0x038F, "HyperX Alloy Origins 65", K::O65, 3, 0),
    (0x0951, 0x1711, "HyperX Alloy Elite 2", K::Elite2, 3, 0), (0x03F0, 0x058F, "HyperX Alloy Elite 2", K::Elite2, 3, 0),
    (0x0951, 0x16E6, "HyperX Alloy Origins Core", K::Core, 2, 2), (0x03F0, 0x098F, "HyperX Alloy Origins Core", K::Core, 2, 2),
    (0x03F0, 0x0CC2, "HyperX Origins 2 65", K::O2_65, 3, 3), (0x03F0, 0x08C2, "HyperX Eve 1800", K::Eve, 2, 2),
];

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for &(vid, pid, name, k, pref, alt) in MODELS {
        let all: Vec<_> = ctx.hid.device_list().filter(|d| d.vendor_id() == vid && d.product_id() == pid).collect();
        let pick = all.iter().find(|d| d.interface_number() == pref && (pref != 3 || d.usage_page() == 0xFF90 || !all.iter().any(|x| x.interface_number() == 3 && x.usage_page() == 0xFF90)))
            .or_else(|| all.iter().find(|d| d.interface_number() == alt));
        let Some(d) = pick else { continue };
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                let mut h = Hx { dev, k, last: None, core_buf: vec![], sent: Instant::now(), info: Info::default() };
                let n = h.order().len();
                h.info = Info {
                    name: name.into(), vendor: "HyperX".into(), kind: if k == K::Eve { "Accessory".into() } else { "Keyboard".into() }, description: name.into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones: vec![Zone::fixed(if k == K::Eve { "LEDs" } else { "Keyboard (left to right)" }, 1, n)], modes: vec![Mode::direct(-1)], min_frame_ms: 33, ..Default::default()
                };
                out.push(Detected::Ok(Box::new(h)));
            }
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close HyperX NGENUITY first)"))),
        }
    }
    out
}
