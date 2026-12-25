//! Patriot Viper V550 mouse (USB HID 0C45:7E18, interface 2, page FF18), from OpenRGB's PatriotViperMouseController.
//! 64-byte feature reports with report id 01: a fixed set-up report once, then per LED 01 13 <led 0-6> FF R G B … <check>,
//! where the last byte is the XOR of the others plus one if that is even, minus one if odd.
use super::{path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const INIT: [u8; 64] = [
    0x01, 0x00, 0x12, 0x12, 0x00, 0x00, 0x00, 0x00, 0x70, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x50, 0xDE, 0x8D, 0x77,
    0x09, 0xDF, 0x8D, 0x77, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x30, 0x58, 0x7C, 0x77, 0x78, 0x81, 0x43, 0x00, 0x30, 0x58, 0x7C, 0x77,
    0x8C, 0x5D, 0x9B, 0x77, 0x00, 0x00, 0x3D, 0x00, 0x98, 0xF5, 0x19, 0x08, 0x00, 0x00, 0x00, 0xEE,
];

struct Viper { dev: HidDevice, info: Info, last: Vec<Option<Rgb>> }

impl Device for Viper {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = vec![None; 7]; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        for led in 0..7usize {
            let c = colors.get(led).copied().unwrap_or([0, 0, 0]);
            if self.last[led] == Some(c) { continue; }
            let mut b = [0u8; 64];
            b[0] = 0x01; b[1] = 0x13; b[2] = led as u8; b[3] = 0xFF; b[4..7].copy_from_slice(&c);
            let x = b[..63].iter().fold(0u8, |a, v| a ^ v);
            b[63] = if x % 2 == 0 { x.wrapping_add(1) } else { x - 1 };
            let _ = self.dev.send_feature_report(&b);
            self.last[led] = Some(c);
        }
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        if d.vendor_id() != 0x0C45 || d.product_id() != 0x7E18 || d.interface_number() != 2 || d.usage_page() != 0xFF18 || d.usage() != 0x01 { continue; }
        if !seen.insert(path_of(d)) { continue; }
        let name = "Patriot Viper V550";
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                let _ = dev.send_feature_report(&INIT);
                out.push(Detected::Ok(Box::new(Viper { dev, last: vec![None; 7], info: Info {
                    name: name.into(), vendor: "Patriot".into(), kind: "Mouse".into(), description: name.into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones: vec![Zone::fixed("Left", 1, 3), Zone::fixed("Right", 1, 3), Zone::fixed("Mousewheel", 0, 1)],
                    modes: vec![Mode::direct(-1)], min_frame_ms: 33, ..Default::default()
                } })));
            }
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close the Patriot Viper software first)"))),
        }
    }
    out
}
