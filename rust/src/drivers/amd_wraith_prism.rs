//! AMD Wraith Prism cooler (USB 2516:0051, interface 1, usage page FF00). From OpenRGB's AMDWraithPrismController:
//! 65-byte output reports, each answered by a 64-byte input report.
//!   enable  41 03 (software control) / 41 80 (built-in)   ·   apply  51 28 00 00 E0
//!   direct  C0 01 <count> 00 then <led id> R G B for each LED (logo 00, fan 01, ring 08..02,10..09)
use super::{hid_find, hid_xfer, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const RING: [u8; 15] = [0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x10, 0x0F, 0x0E, 0x0D, 0x0C, 0x0B, 0x0A, 0x09];

struct Prism { dev: HidDevice, info: Info, last: Option<Vec<Rgb>> }

impl Prism {
    fn x(&self, b: &[u8]) { hid_xfer(&self.dev, b, 65, 20); }
    fn packet(&self, leds: &[(u8, Rgb)]) {
        let mut p = vec![0xC0, 0x01, leds.len() as u8, 0x00];
        for (id, c) in leds { p.extend([*id, c[0], c[1], c[2]]); }
        self.x(&p);
    }
}

impl Device for Prism {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.x(&[0x41, 0x03]); self.x(&[0x51, 0x28, 0x00, 0x00, 0xE0]); self.last = None; }
    fn set_colors(&mut self, c: &[Rgb]) {
        if self.last.as_deref() == Some(c) || c.len() < 17 { return; }
        self.last = Some(c.to_vec());
        self.packet(&[(0x00, c[0]), (0x01, c[1])]);
        self.packet(&RING.iter().zip(&c[2..17]).map(|(i, c)| (*i, *c)).collect::<Vec<_>>());
    }
    fn close(&mut self) { self.x(&[0x41, 0x80]); self.x(&[0x51, 0x28, 0x00, 0x00, 0xE0]); }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    hid_find(ctx, 0x2516, &[0x0051], Some(1), Some(0xFF00)).into_iter().map(|d| match ctx.hid.open_path(d.path()) {
        Ok(dev) => Detected::Ok(Box::new(Prism { dev, last: None, info: Info {
            name: "AMD Wraith Prism".into(), vendor: "AMD".into(), kind: "Cooler".into(), description: "AMD Wraith Prism CPU cooler".into(),
            location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
            zones: vec![Zone::fixed("Logo", 0, 1), Zone::fixed("Fan", 0, 1), Zone::fixed("Ring", 1, 15)], modes: vec![Mode::direct(-1)], min_frame_ms: 33, ..Default::default()
        } })),
        Err(e) => Detected::Err(format!("AMD Wraith Prism: {e}")),
    }).collect()
}
