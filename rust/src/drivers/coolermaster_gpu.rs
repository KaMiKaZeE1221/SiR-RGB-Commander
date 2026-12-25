//! Cooler Master lighting on AMD Radeon RX 6000 reference cards (USB 2516:014D, RX 6900 2516:015B; interface 1).
//! Protocol as documented by OpenRGB's CMR6000Controller (untested here). One colour (the logo):
//!   41 80 · [RX 6900: 51 9C 01 00 R G B 00 00 00] · 51 2C 01 00 00 FF 00 FF FF FF R G B 00 00 00 FF… ·
//!   51 A0 01 00 00 03 00 00 05 06 00… · 51 28 00 00 E0

use super::{hid_drain, hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const VID: u16 = 0x2516;
const MODELS: &[(u16, &str)] = &[(0x014D, "Cooler Master Radeon RX 6000 GPU"), (0x015B, "Cooler Master Radeon RX 6900 GPU")];
const PID_6900: u16 = 0x015B;

struct Gpu { dev: HidDevice, info: Info, pid: u16, last: Option<Rgb> }

impl Gpu {
    fn ask(&self, bytes: &[u8]) { hid_drain(&self.dev, 8); hid_write(&self.dev, bytes, 65); hid_read(&self.dev, 250); }
}

/// The mode report for Direct (mode 0, speed FF, brightness FF) with colour `c`.
fn mode_report(c: Rgb) -> [u8; 65] {
    let mut b = [0xFFu8; 65];
    b[..8].copy_from_slice(&[0x00, 0x51, 0x2C, 0x01, 0x00, 0x00, 0xFF, 0x00]);
    b[10] = 0xFF;
    b[11..14].copy_from_slice(&c);
    b[14..17].copy_from_slice(&[0, 0, 0]);
    b
}

impl Device for Gpu {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        let c = colors.first().copied().unwrap_or([0, 0, 0]);
        if self.last == Some(c) { return; }
        self.ask(&[0x00, 0x41, 0x80]);
        if self.pid == PID_6900 { self.ask(&[0x00, 0x51, 0x9C, 0x01, 0x00, c[0], c[1], c[2], 0, 0, 0]); }
        hid_write(&self.dev, &mode_report(c), 65);
        let mut cfg = vec![0x00, 0x51, 0xA0, 0x01, 0x00, 0x00, 0x03, 0x00, 0x00, 0x05, 0x06];
        cfg.extend_from_slice(&[0x00; 15]); // effect per LED slot (Direct = 0)
        self.ask(&cfg);
        self.ask(&[0x00, 0x51, 0x28, 0x00, 0x00, 0xE0]);
        self.last = Some(c);
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for d in ctx.hid.device_list() {
        let Some(&(pid, name)) = MODELS.iter().find(|m| d.vendor_id() == VID && m.0 == d.product_id()) else { continue };
        if d.interface_number() != 1 && d.interface_number() >= 0 { continue; }
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => out.push(Detected::Ok(Box::new(Gpu {
                dev, pid, last: None,
                info: Info {
                    name: name.into(), vendor: "Cooler Master".into(), kind: "GPU".into(), description: "Cooler Master GPU lighting (untested)".into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones: vec![Zone::fixed("GPU", 0, 1)], modes: vec![Mode::direct(-1)], min_frame_ms: 120, ..Default::default()
                },
            }))),
            Err(e) => out.push(Detected::Err(format!("{name}: {e}"))),
        }
        break;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_mode_report() {
        let b = mode_report([1, 2, 3]);
        assert_eq!(&b[..17], &[0, 0x51, 0x2C, 1, 0, 0, 0xFF, 0, 0xFF, 0xFF, 0xFF, 1, 2, 3, 0, 0, 0]);
        assert_eq!(b[64], 0xFF);
    }
}
