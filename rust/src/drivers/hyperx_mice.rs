//! HyperX Pulsefire mice and mousemats, from OpenRGB's HyperX mouse / mousemat controllers (0951:xxxx and HP 03F0:xxxx).
//!   Surge: feature 07 14 00 A0, then 32 R / 32 G / 32 B for the ring, logo at 0x6C (264 bytes).
//!   FPS Pro / Core: feature 07 0A R G B 00 00 00 A0. Raid: feature 07 0A R G B R G B A0.
//!   Haste: feature 04 F2 … 02, then 81 R G B … 02. Dart: write D2 <led 10 scroll / 00 logo> 00 08 RGB RGB 64 00.
//!   Fury Ultra / Pulsefire Mat: feature 04 F2 … 02, then two reports of 16 × (81 R G B).
//! These boards fall back to their saved lighting when nothing arrives for a while, so the last frame is re-sent each second.
use super::{hid_write, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum K { Surge, FpsPro, Raid, Haste, Dart, Mat, MatXl }

struct Hm { dev: HidDevice, info: Info, k: K, last: Option<Vec<Rgb>>, sent: Instant }

impl Hm {
    fn feature(&self, b: &[u8], len: usize) { let mut v = vec![0u8; len]; v[..b.len()].copy_from_slice(b); let _ = self.dev.send_feature_report(&v); }
    fn send(&mut self, c: &[Rgb]) {
        let g = |i: usize| c.get(i).copied().unwrap_or([0, 0, 0]);
        match self.k {
            K::Surge => {
                let mut b = vec![0u8; 264];
                b[0] = 0x07; b[1] = 0x14; b[3] = 0xA0;
                for i in 0..32 { let x = g(i); b[8 + i] = x[0]; b[0x28 + i] = x[1]; b[0x48 + i] = x[2]; }
                let l = g(32); b[0x6C] = l[0]; b[0x6D] = l[1]; b[0x6E] = l[2];
                let _ = self.dev.send_feature_report(&b);
            }
            K::FpsPro => { let x = g(0); self.feature(&[0x07, 0x0A, x[0], x[1], x[2], 0, 0, 0, 0xA0], 264); }
            K::Raid => { let (a, b) = (g(0), g(1)); self.feature(&[0x07, 0x0A, a[0], a[1], a[2], b[0], b[1], b[2], 0xA0], 264); sleep_ms(10); }
            K::Haste => {
                let x = g(0);
                self.feature(&[0x00, 0x04, 0xF2, 0, 0, 0, 0, 0, 0x02], 65);
                self.feature(&[0x00, 0x81, x[0], x[1], x[2], 0, 0, 0, 0x02], 65);
            }
            K::Dart => {
                for (led, x) in [(0x10u8, g(0)), (0x00, g(1))] {
                    hid_write(&self.dev, &[0x00, 0xD2, led, 0x00, 0x08, x[0], x[1], x[2], x[0], x[1], x[2], 0x64, 0x00], 65);
                    sleep_ms(2);
                }
            }
            K::Mat | K::MatXl => {
                self.feature(&[0x00, 0x04, 0xF2, 0, 0, 0, 0, 0, 0, 0x02], 65);
                for p in 0..2 {
                    let mut b = vec![0u8];
                    for i in 0..16 { let x = g(p * 16 + i); b.extend([0x81, x[0], x[1], x[2]]); }
                    self.feature(&b, 65);
                }
            }
        }
        self.sent = Instant::now();
    }
}

impl Device for Hm {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.send(colors);
        self.last = Some(colors.to_vec());
    }
    fn idle(&mut self) {
        if self.k != K::Dart && self.sent.elapsed() > Duration::from_millis(1000) { if let Some(l) = self.last.clone() { self.send(&l); } }
    }
}

// vid, pid, name, kind, accepted (interface, usage page) pairs
const MODELS: &[(u16, u16, &str, K, &[(i32, u16)])] = &[
    (0x0951, 0x16D3, "HyperX Pulsefire Surge", K::Surge, &[(1, 0xFF01)]), (0x03F0, 0x0490, "HyperX Pulsefire Surge", K::Surge, &[(1, 0xFF01)]),
    (0x0951, 0x16D7, "HyperX Pulsefire FPS Pro", K::FpsPro, &[(1, 0xFF01)]),
    (0x0951, 0x16DE, "HyperX Pulsefire Core", K::FpsPro, &[(1, 0xFF01)]), (0x03F0, 0x0D8F, "HyperX Pulsefire Core", K::FpsPro, &[(1, 0xFF01)]),
    (0x0951, 0x16E1, "HyperX Pulsefire Dart (wireless)", K::Dart, &[(2, 0xFF00)]), (0x03F0, 0x068E, "HyperX Pulsefire Dart (wireless)", K::Dart, &[(2, 0xFF00)]),
    (0x0951, 0x16E2, "HyperX Pulsefire Dart", K::Dart, &[(1, 0xFF13)]), (0x03F0, 0x088E, "HyperX Pulsefire Dart", K::Dart, &[(1, 0xFF13)]),
    (0x0951, 0x16E4, "HyperX Pulsefire Raid", K::Raid, &[(1, 0xFF01)]),
    (0x0951, 0x1727, "HyperX Pulsefire Haste", K::Haste, &[(3, 0xFF90), (-1, 0x0001)]), (0x03F0, 0x0F8F, "HyperX Pulsefire Haste", K::Haste, &[(3, 0xFF90), (0, 0x0001)]),
    (0x0951, 0x1705, "HyperX Fury Ultra", K::Mat, &[(0, 0)]),
    (0x03F0, 0x0F8D, "HyperX Pulsefire Mat", K::Mat, &[(1, 0xFF90)]),
    (0x0951, 0x1741, "HyperX Pulsefire Mat RGB XL", K::MatXl, &[(1, 0xFF90), (0, 0x000C)]),
];

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for &(vid, pid, name, k, want) in MODELS {
        let all: Vec<_> = ctx.hid.device_list().filter(|d| d.vendor_id() == vid && d.product_id() == pid).collect();
        let pick = want.iter().find_map(|&(i, p)| all.iter().find(|d| (i < 0 || d.interface_number() == i) && (p == 0 || d.usage_page() == p)));
        let Some(d) = pick else { continue };
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                let (kind, zones) = match k {
                    K::Surge => ("Mouse", vec![Zone::fixed("Ring", 1, 32), Zone::fixed("Logo", 0, 1)]),
                    K::FpsPro | K::Haste => ("Mouse", vec![Zone::fixed("Logo", 0, 1)]),
                    K::Raid | K::Dart => ("Mouse", vec![Zone::fixed("Scroll Wheel", 0, 1), Zone::fixed("Logo", 0, 1)]),
                    K::Mat => ("Mousemat", vec![Zone::fixed("Underglow", 1, 15), Zone::fixed("Strip", 1, 5)]),
                    K::MatXl => ("Mousemat", vec![Zone::fixed("Underglow", 1, 2)]),
                };
                out.push(Detected::Ok(Box::new(Hm { dev, k, last: None, sent: Instant::now(), info: Info {
                    name: name.into(), vendor: "HyperX".into(), kind: kind.into(), description: name.into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones, modes: vec![Mode::direct(-1)], min_frame_ms: if k == K::Dart { 60 } else { 33 }, ..Default::default()
                } })));
            }
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close HyperX NGENUITY first)"))),
        }
    }
    out
}
