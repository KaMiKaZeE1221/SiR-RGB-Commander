//! Roccat (Turtle Beach) mice, keyboard and headset, from OpenRGB's Roccat controllers (USB 1E7D:xxxx).
//!   Burst Core / Burst Pro / Kone Pro: feature 0E 06 01 01 00 FF takes software control (…00… gives it back),
//!     then 0D 0B + RGB per LED (11 bytes).
//!   Kone AIMO / AIMO 16K: same take-over, then 0D 2E + 11 × (R G B 0) (46 bytes).
//!   Kone XTD: feature 10 10 02 01 + 4 × RGB; 10 10 00 FF hands it back.
//!   Burst Pro Air: feature 06 01 4C 06 06 01 0B FF 0F (direct), then 06 01 4C 06 14 + 4 × (n FF R G B).
//!   Kone Pro Air: write 00 10 10 0B 00 09 64 64 64 0B + 2 × RGB.
//!   Horde AIMO keyboard: feature 13 08 01, then 18 18 FF FF + 6 × RGB + 16-bit sum (24 bytes).
//!   Elo 7.1 headset: writes FF 01 / FF 02 / FF 03 00 01 once, then FF 04 00 00 R G B.
//! Models that only take colours by rewriting a saved profile (Kova, Kone XP, Sense AIMO, Vulcan) are not included.
use super::{hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum K { Burst, KoneAimo, Xtd, BurstAir, KoneProAir, Horde, Elo }

struct Rc { dev: HidDevice, info: Info, k: K, last: Option<Vec<Rgb>>, sent: Instant }

impl Rc {
    fn feat(&self, b: &[u8], len: usize) { let mut v = vec![0u8; len]; v[..b.len()].copy_from_slice(b); let _ = self.dev.send_feature_report(&v); }
    fn send(&mut self, c: &[Rgb]) {
        let g = |i: usize| c.get(i).copied().unwrap_or([0, 0, 0]);
        match self.k {
            K::Burst => { let mut b = vec![0x0D, 0x0B]; for x in c { b.extend_from_slice(x); } self.feat(&b, 11); }
            K::KoneAimo => { let mut b = vec![0x0D, 0x2E]; for i in 0..11 { let x = g(i); b.extend([x[0], x[1], x[2], 0]); } self.feat(&b, 46); }
            K::Xtd => { let mut b = vec![0x10, 0x10, 0x02, 0x01]; for i in 0..4 { b.extend_from_slice(&g(i)); } self.feat(&b, 16); }
            K::BurstAir => { let mut b = vec![0x06, 0x01, 0x4C, 0x06, 0x14]; for i in 0..4 { let x = g(i); b.extend([i as u8 + 1, 0xFF, x[0], x[1], x[2]]); } self.feat(&b, 30); }
            K::KoneProAir => { let (a, d) = (g(0), g(1)); hid_write(&self.dev, &[0x00, 0x10, 0x10, 0x0B, 0x00, 0x09, 0x64, 0x64, 0x64, 0x0B, a[0], a[1], a[2], d[0], d[1], d[2]], 16); }
            K::Horde => {
                let mut b = vec![0x18u8, 0x18, 0xFF, 0xFF];
                for i in 0..6 { b.extend_from_slice(&g(i)); }
                let sum: u32 = b.iter().map(|&x| x as u32).sum();
                b.extend([sum as u8, (sum >> 8) as u8]);
                let _ = self.dev.send_feature_report(&b);
                let mut r = [0u8; 3]; r[0] = 0x18; let _ = self.dev.get_feature_report(&mut r);
            }
            K::Elo => { let x = g(0); hid_write(&self.dev, &[0xFF, 0x04, 0, 0, x[0], x[1], x[2]], 16); }
        }
        self.sent = Instant::now();
    }
    fn take(&self, on: bool) {
        match self.k {
            K::Burst | K::KoneAimo => self.feat(&[0x0E, 0x06, 0x01, on as u8, 0x00, 0xFF], 6),
            K::Xtd if !on => self.feat(&[0x10, 0x10, 0x00, 0xFF], 16),
            K::BurstAir if on => self.feat(&[0x06, 0x01, 0x4C, 0x06, 0x06, 0x01, 0x0B, 0xFF, 0x0F], 30),
            K::Horde if on => self.feat(&[0x13, 0x08, 0x01], 8),
            K::Elo if on => {
                hid_write(&self.dev, &[0xFF, 0x01], 16);
                hid_write(&self.dev, &[0xFF, 0x02], 16);
                hid_write(&self.dev, &[0xFF, 0x03, 0x00, 0x01], 16);
            }
            _ => {}
        }
    }
}

impl Device for Rc {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.take(true); self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.send(colors);
        self.last = Some(colors.to_vec());
    }
    fn idle(&mut self) {
        if self.sent.elapsed() > Duration::from_secs(2) { if let Some(l) = self.last.clone() { self.send(&l); } }
    }
    fn close(&mut self) { self.take(false); }
}

// pid, name, kind, interface, usage page, usage (0 = any)
const MODELS: &[(u16, &str, K, i32, u16, u16)] = &[
    (0x2DE6, "Roccat Burst Core", K::Burst, 3, 0xFF01, 1), (0x2DE1, "Roccat Burst Pro", K::Burst, 3, 0xFF01, 1),
    (0x2C88, "Roccat Kone Pro", K::Burst, 3, 0xFF01, 1),
    (0x2E27, "Roccat Kone AIMO", K::KoneAimo, 0, 0x0B, 0), (0x2E2C, "Roccat Kone AIMO 16K", K::KoneAimo, 0, 0x0B, 0),
    (0x2E22, "Roccat Kone XTD", K::Xtd, 0, 0x0B, 0),
    (0x2CA6, "Roccat Burst Pro Air", K::BurstAir, 0, 0x01, 2),
    (0x2C8E, "Roccat Kone Pro Air", K::KoneProAir, 2, 0xFF00, 1), (0x2C92, "Roccat Kone Pro Air", K::KoneProAir, 1, 0xFF13, 1),
    (0x303E, "Roccat Horde AIMO", K::Horde, 1, 0x0B, 0),
    (0x3A34, "Roccat Elo 7.1", K::Elo, 3, 0x0C, 1),
];

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for &(pid, name, k, iface, page, usage) in MODELS {
        let Some(d) = ctx.hid.device_list().find(|d| d.vendor_id() == 0x1E7D && d.product_id() == pid && d.interface_number() == iface
            && d.usage_page() == page && (usage == 0 || d.usage() == usage)) else { continue };
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                let (kind, zones) = match k {
                    K::Burst if pid == 0x2DE6 => ("Mouse", vec![Zone::fixed("Logo", 0, 1)]),
                    K::Burst => ("Mouse", vec![Zone::fixed("Scroll Wheel", 0, 1), Zone::fixed("Logo", 0, 1)]),
                    K::KoneAimo => ("Mouse", vec![Zone::fixed("Scroll Wheel", 0, 1), Zone::fixed("Left Strip", 1, 4), Zone::fixed("Right Strip", 1, 4), Zone::fixed("Lower Left", 0, 1), Zone::fixed("Lower Right", 0, 1)]),
                    K::Xtd => ("Mouse", vec![Zone::fixed("LEDs", 1, 4)]),
                    K::BurstAir => ("Mouse", vec![Zone::fixed("LEDs", 1, 4)]),
                    K::KoneProAir => ("Mouse", vec![Zone::fixed("Left", 0, 1), Zone::fixed("Right", 0, 1)]),
                    K::Horde => ("Keyboard", vec![Zone::fixed("Keyboard", 1, 6)]),
                    K::Elo => ("Headset", vec![Zone::fixed("Headset", 0, 1)]),
                };
                out.push(Detected::Ok(Box::new(Rc { dev, k, last: None, sent: Instant::now(), info: Info {
                    name: name.into(), vendor: "Roccat".into(), kind: kind.into(), description: name.into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones, modes: vec![Mode::direct(-1)], min_frame_ms: 33, ..Default::default()
                } })));
            }
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close Roccat Swarm first)"))),
        }
    }
    out
}
