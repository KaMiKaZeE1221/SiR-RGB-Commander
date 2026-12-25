//! HyperX QuadCast S / DuoCast and QuadCast 2 S microphones, from OpenRGB's HyperXMicrophone controllers.
//!   QuadCast S / DuoCast (0951:171F, 03F0:xxxx, interface 0): 65-byte feature report 00 81 R G B 81 R G B (top, bottom),
//!     then 00 04 F2 … 00 01 at byte 9 to show it. The colours fade back unless they are sent again about every 50 ms.
//!   QuadCast 2 S (03F0:02B5, interface 1, page FF13): 64-byte reports 44 01 06, then 44 02 <packet 0-5> 00 + 20 × RGB
//!     for its 108 LEDs; each report is answered. Sent again every second to keep control.
use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

const QUADCAST_S: &[(u16, u16, &str)] = &[
    (0x0951, 0x171F, "HyperX QuadCast S"), (0x03F0, 0x0F8B, "HyperX QuadCast S"), (0x03F0, 0x068C, "HyperX QuadCast S"),
    (0x03F0, 0x0294, "HyperX QuadCast S"), (0x03F0, 0x028C, "HyperX QuadCast S"), (0x03F0, 0x048C, "HyperX QuadCast S"),
    (0x03F0, 0x0D8B, "HyperX QuadCast S"), (0x03F0, 0x098C, "HyperX DuoCast"),
];
const QUADCAST_2S: (u16, u16) = (0x03F0, 0x02B5);
const LEDS_2S: usize = 108;

struct Mic { dev: HidDevice, info: Info, v2: bool, sent: Instant, last: Option<Vec<Rgb>> }

impl Mic {
    fn send(&mut self, colors: &[Rgb]) {
        let c = |i: usize| colors.get(i).copied().unwrap_or([0, 0, 0]);
        if self.v2 {
            let mut b = vec![0x44, 0x01, 0x06];
            hid_write(&self.dev, &b, 64);
            let _ = hid_read(&self.dev, 100);
            for p in 0..6usize {
                b = vec![0x44, 0x02, p as u8, 0x00];
                for i in p * 20..((p + 1) * 20).min(LEDS_2S) { b.extend(c(i)); }
                hid_write(&self.dev, &b, 64);
                let _ = hid_read(&self.dev, 100);
            }
        } else {
            let (t, m) = (c(0), c(1));
            let mut b = vec![0u8; 65];
            b[1] = 0x81; b[2..5].copy_from_slice(&t); b[5] = 0x81; b[6..9].copy_from_slice(&m);
            let _ = self.dev.send_feature_report(&b);
            sleep_ms(15);
            let mut r = vec![0u8; 65];
            r[1] = 0x04; r[2] = 0xF2; r[9] = 0x01;
            let _ = self.dev.send_feature_report(&r);
        }
        self.sent = Instant::now();
    }
}

impl Device for Mic {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.v2 && self.last.as_deref() == Some(colors) { return; }
        self.send(colors);
        self.last = Some(colors.to_vec());
    }
    // The QuadCast S needs its colours streamed: keep re-sending the last frame.
    fn easing(&self) -> bool { !self.v2 && self.last.is_some() }
    fn tick(&mut self) { if let Some(c) = self.last.clone() { self.send(&c); } }
    fn idle(&mut self) { if self.v2 && self.sent.elapsed() > Duration::from_millis(1000) { if let Some(c) = self.last.clone() { self.send(&c); } } }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        let (vid, pid) = (d.vendor_id(), d.product_id());
        let v2 = (vid, pid) == QUADCAST_2S;
        let name = if v2 {
            if d.interface_number() != 1 || d.usage_page() != 0xFF13 || d.usage() != 0xFF00 { continue; }
            "HyperX QuadCast 2 S"
        } else {
            let Some(&(_, _, n)) = QUADCAST_S.iter().find(|m| m.0 == vid && m.1 == pid) else { continue };
            if d.interface_number() != 0 { continue; }
            // interface 0 has several collections; the lighting one is on page FF90 when it is listed
            let has_ff90 = ctx.hid.device_list().any(|o| o.vendor_id() == vid && o.product_id() == pid && o.interface_number() == 0 && o.usage_page() == 0xFF90);
            if has_ff90 && d.usage_page() != 0xFF90 { continue; }
            n
        };
        if !seen.insert((vid, pid, d.serial_number().unwrap_or("").to_string(), d.interface_number())) { continue; }
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => out.push(Detected::Ok(Box::new(Mic { dev, v2, sent: Instant::now(), last: None, info: Info {
                name: name.into(), vendor: "HyperX".into(), kind: "Microphone".into(), description: name.into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                zones: if v2 { vec![Zone::fixed("Microphone", 1, LEDS_2S)] } else { vec![Zone::fixed("Microphone (top, bottom)", 1, 2)] },
                modes: vec![Mode::direct(-1)], min_frame_ms: if v2 { 60 } else { 50 }, ..Default::default()
            } }))),
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close HyperX NGENUITY first)"))),
        }
    }
    out
}
