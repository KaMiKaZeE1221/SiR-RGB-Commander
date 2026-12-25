//! Cooler Master mice and mouse mats over USB HID. Protocols as documented by OpenRGB (untested here):
//!   MM530 / MM720 / MM730 (CMMMController, interface 1): init 41 80; direct on 51 30 · 51 <2C|2B> 00 00 B0 00 20 FF FF FF 00… FF · 51 28 00 00 B0,
//!     colours 51 A8 00 00 … (wheel, buttons and logo at model-specific offsets)
//!   MM711 (CMMM711Controller, interface 1): init 41 80; colours 51 A8 00 00 <wheel RGB> <logo RGB>
//!   MM712 (CMMM712Controller, interface 3, usage page 0xFF0A): direct on 5A 81 02, colours 5A 81 03 R G B, off 5A 81 01
//!   MP750 mats (CMMP750Controller): static colour 01 04 R G B <speed>
//! Every report but the MM712 direct ones and the MP750 ones is answered by the device.

use super::{hid_drain, hid_match, hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const VID: u16 = 0x2516;
const MM530: u16 = 0x0065;
const MM711: u16 = 0x0101;
const MM712: u16 = 0x0169;
const MM720: u16 = 0x0141;
const MM730: u16 = 0x0165;
const MP750: &[(u16, &str)] = &[(0x0109, "Cooler Master MP750 XL"), (0x0107, "Cooler Master MP750 Large"), (0x0105, "Cooler Master MP750 Medium")];
/// MP750 speed table (index 0 slowest … 8 fastest).
const MP750_SPEEDS: [u8; 9] = [0xFF, 0xE0, 0xC0, 0xA0, 0x80, 0x60, 0x40, 0x20, 0x00];

#[derive(Clone, Copy, PartialEq)]
enum Kind { Mm, Mm711, Mm712, Mp750 }

struct Mouse { dev: HidDevice, info: Info, kind: Kind, pid: u16, speed: u8, direct: bool, last: Option<Vec<Rgb>> }

impl Mouse {
    fn ask(&self, bytes: &[u8]) { hid_drain(&self.dev, 8); hid_write(&self.dev, bytes, 65); hid_read(&self.dev, 250); }
    fn enter_direct(&mut self) {
        match self.kind {
            Kind::Mm => {
                let cmd = if self.pid == MM530 { 0x2C } else { 0x2B };
                self.ask(&[0x00, 0x51, 0x30, 0x00, 0x00]);
                let mut b = [0xFFu8; 65];
                b[..17].copy_from_slice(&[0x00, 0x51, cmd, 0x00, 0x00, 0xB0, 0x00, 0x20, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
                self.ask(&b);
                self.ask(&[0x00, 0x51, 0x28, 0x00, 0x00, 0xB0]);
            }
            Kind::Mm711 => {} // its colour reports apply directly
            Kind::Mm712 => hid_write(&self.dev, &[0x00, 0x5A, 0x81, 0x02], 65),
            Kind::Mp750 => {}
        }
        self.direct = true;
    }
}

impl Device for Mouse {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.direct = false; self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        let n = self.info.zones[0].leds;
        let c: Vec<Rgb> = (0..n).map(|i| colors.get(i).copied().unwrap_or([0, 0, 0])).collect();
        if self.last.as_ref() == Some(&c) { return; }
        if !self.direct { self.enter_direct(); }
        match self.kind {
            Kind::Mm => {
                // LEDs: wheel, [buttons on MM530], logo
                let (wheel, buttons, logo) = if n == 3 { (c[0], c[1], c[2]) } else { (c[0], [0, 0, 0], c[1]) };
                let mut b = [0u8; 65];
                b[1] = 0x51; b[2] = 0xA8;
                let (btn_at, wheel_at) = if self.pid == MM530 { (5, 11) } else { (11, 5) };
                b[btn_at..btn_at + 3].copy_from_slice(&buttons);
                b[8..11].copy_from_slice(&logo);
                b[wheel_at..wheel_at + 3].copy_from_slice(&wheel);
                self.ask(&b);
            }
            Kind::Mm711 => {
                let mut b = [0u8; 65];
                b[1] = 0x51; b[2] = 0xA8;
                b[5..8].copy_from_slice(&c[0]);
                b[8..11].copy_from_slice(&c[1]);
                self.ask(&b);
            }
            Kind::Mm712 => hid_write(&self.dev, &[0x00, 0x5A, 0x81, 0x03, c[0][0], c[0][1], c[0][2]], 65),
            Kind::Mp750 => hid_write(&self.dev, &[0x00, 0x01, 0x04, c[0][0], c[0][1], c[0][2], MP750_SPEEDS[self.speed as usize]], 65),
        }
        self.last = Some(c);
    }
    fn close(&mut self) { if self.kind == Kind::Mm712 && self.direct { hid_write(&self.dev, &[0x00, 0x5A, 0x81, 0x01], 65); } }
}

fn open(ctx: &Ctx, d: &hidapi::DeviceInfo, name: &str, kind: Kind, kind_name: &str, leds: &[&str]) -> Detected {
    let dev = match ctx.hid.open_path(d.path()) { Ok(x) => x, Err(e) => return Detected::Err(format!("{name}: {e}")) };
    let mut speed = 4u8; // normal
    if kind == Kind::Mm || kind == Kind::Mm711 {
        hid_drain(&dev, 8);
        hid_write(&dev, &[0x00, 0x41, 0x80], 65); // init, sent once when the device is opened
        hid_read(&dev, 250);
    }
    if kind == Kind::Mp750 {
        // Status: 80 05 <mode> R G B <speed byte>; keep the mat's own speed setting.
        hid_drain(&dev, 8);
        hid_write(&dev, &[0x00, 0x07], 65);
        let r = hid_read(&dev, 250);
        if r.len() > 6 && r[0] == 0x80 && r[1] == 0x05 {
            speed = MP750_SPEEDS.iter().take_while(|s| **s >= r[6]).count().saturating_sub(1).min(8) as u8;
        }
    }
    let zname = if leds.len() == 1 { leds[0] } else { name };
    Detected::Ok(Box::new(Mouse {
        dev, kind, pid: d.product_id(), speed, direct: false, last: None,
        info: Info {
            name: name.into(), vendor: "Cooler Master".into(), kind: kind_name.into(), description: format!("{name} lighting ({}; untested)", leds.join(", ")),
            location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
            zones: vec![Zone::fixed(zname, if leds.len() == 1 { 0 } else { 1 }, leds.len())], modes: vec![Mode::direct(-1)],
            min_frame_ms: if kind == Kind::Mm712 || kind == Kind::Mp750 { 20 } else { 33 }, ..Default::default()
        },
    }))
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = vec![];
    for d in ctx.hid.device_list() {
        if d.vendor_id() != VID || seen.contains(&path_of(d)) { continue; }
        let pid = d.product_id();
        let r = match pid {
            MM530 if hid_match(d, 1, 0xFF00, 1) => open(ctx, d, "Cooler Master MM530", Kind::Mm, "Mouse", &["Scroll Wheel", "Buttons", "Logo"]),
            MM720 if hid_match(d, 1, 0xFF00, 1) => open(ctx, d, "Cooler Master MM720", Kind::Mm, "Mouse", &["Scroll Wheel", "Logo"]),
            MM730 if hid_match(d, 1, 0xFF00, 1) => open(ctx, d, "Cooler Master MM730", Kind::Mm, "Mouse", &["Scroll Wheel", "Logo"]),
            MM711 if hid_match(d, 1, 0xFF00, 1) => open(ctx, d, "Cooler Master MM711", Kind::Mm711, "Mouse", &["Scroll Wheel", "Logo"]),
            MM712 if hid_match(d, 3, 0xFF0A, 2) => open(ctx, d, "Cooler Master MM712", Kind::Mm712, "Mouse", &["Logo"]),
            _ => match MP750.iter().find(|m| m.0 == pid) {
                Some(&(_, name)) if d.usage_page() == 0xFF00 && d.usage() == 1 => open(ctx, d, name, Kind::Mp750, "Mousemat", &["Mousepad"]),
                _ => continue,
            },
        };
        seen.push(path_of(d));
        out.push(r);
    }
    out
}
