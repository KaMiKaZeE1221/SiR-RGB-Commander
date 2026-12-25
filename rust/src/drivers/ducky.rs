//! Ducky Shine 7 / One 2 RGB and One 2 RGB TKL keyboards (USB HID 04D9:0348 / 0356, interface 1), from OpenRGB's
//! DuckyKeyboardController. 65-byte output reports (report id 0):
//!   41 01 once to take over; per frame 56 81 00 00 01 00 00 00 08 00 00 00 AA AA AA AA, then eight 56 83 <n> reports
//!   carrying the key colours as R G B (the first one has a small header and starts the data at byte 19), then 51 28 00 00 FF.
//! Keys are listed column by column from the top left (6 per column), as the keyboard numbers them.
use super::{hid_write, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const MODELS: &[(u16, &str, usize)] = &[(0x0348, "Ducky Shine 7 / One 2 RGB", 132), (0x0356, "Ducky One 2 RGB TKL", 108)];
const DATA_LEDS: usize = 155;

struct Ducky { dev: HidDevice, info: Info, leds: usize, last: Option<Vec<Rgb>> }

impl Ducky {
    fn w(&self, bytes: &[u8]) { hid_write(&self.dev, &[&[0u8][..], bytes].concat(), 65); sleep_ms(2); }
}

impl Device for Ducky {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.w(&[0x41, 0x01]); self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let mut data = vec![0u8; DATA_LEDS * 3];
        for i in 0..self.leds.min(colors.len()) { data[i * 3..i * 3 + 3].copy_from_slice(&colors[i]); }
        self.w(&[0x56, 0x81, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0xAA, 0xAA, 0xAA, 0xAA]);
        let mut at = 0;
        for p in 0..8u8 {
            let mut b = vec![0u8; 64];
            b[0] = 0x56; b[1] = 0x83; b[2] = p;
            let start = if p == 0 {
                b[4] = 0x01; b[8] = 0x80; b[9] = 0x01; b[0x0B] = 0xC1; b[0x10..0x14].fill(0xFF);
                0x18
            } else { 0x04 };
            let n = (64 - start).min(data.len() - at);
            b[start..start + n].copy_from_slice(&data[at..at + n]);
            at += n;
            self.w(&b);
        }
        self.w(&[0x51, 0x28, 0x00, 0x00, 0xFF]);
        self.last = Some(colors.to_vec());
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        if d.vendor_id() != 0x04D9 || d.interface_number() != 1 { continue; }
        let Some(&(pid, name, leds)) = MODELS.iter().find(|m| m.0 == d.product_id()) else { continue };
        if !seen.insert((pid, d.serial_number().unwrap_or("").to_string())) { continue; }
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => out.push(Detected::Ok(Box::new(Ducky { dev, leds, last: None, info: Info {
                name: name.into(), vendor: "Ducky".into(), kind: "Keyboard".into(), description: format!("{name} (keys column by column from the top left)"),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                zones: vec![Zone::fixed("Keyboard", 1, leds)], modes: vec![Mode::direct(-1)], min_frame_ms: 40, ..Default::default()
            } }))),
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close the Ducky software first)"))),
        }
    }
    out
}
