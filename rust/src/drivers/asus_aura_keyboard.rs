//! ASUS ROG Aura keyboards over USB (interface 1, usage page 0xFF00).
//! Direct packets (from OpenRGB's AsusAuraKeyboardController): 00 C0 81 <count> 00, then <count> x (key, R, G, B),
//! at most 15 keys per 65-byte packet. Key codes are column * 8 + row; the keys are driven as columns.

use super::{hid_drain, hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const VID: u16 = 0x0B05;
const SCOPE_II_96: &[u8] = &[0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 24, 25, 26, 27, 28, 32, 33, 34, 35, 36, 40, 41, 42, 43, 44, 45,
    48, 49, 50, 51, 52, 53, 56, 57, 58, 59, 60, 61, 64, 65, 66, 67, 68, 72, 73, 74, 75, 76, 80, 81, 82, 83, 84, 85, 88, 89, 90, 91, 92, 93,
    96, 97, 98, 99, 100, 101, 104, 105, 106, 107, 109, 112, 116, 117, 120, 121, 122, 123, 124, 125, 128, 129, 130, 131, 132, 133,
    137, 138, 139, 140, 141, 145, 146, 148];
pub(crate) const MODELS: &[(u16, &str, &[u8])] = &[(0x1AAE, "ASUS ROG Strix Scope II 96 Wireless", SCOPE_II_96)];

struct AuraKb { dev: HidDevice, info: Info, keys: &'static [u8], cols: Vec<u8>, last: Option<Vec<Rgb>> }

impl Device for AuraKb {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        let c: Vec<Rgb> = (0..self.cols.len()).map(|i| colors.get(i).copied().unwrap_or([0, 0, 0])).collect();
        if self.last.as_ref() == Some(&c) { return; }
        let color_of = |k: u8| c[self.cols.iter().position(|x| *x == k >> 3).unwrap_or(0)];
        for chunk in self.keys.chunks(15) {
            let mut b = vec![0x00, 0xC0, 0x81, chunk.len() as u8, 0x00];
            for k in chunk { let col = color_of(*k); b.extend_from_slice(&[*k, col[0], col[1], col[2]]); }
            hid_drain(&self.dev, 16);
            hid_write(&self.dev, &b, 65);
            hid_read(&self.dev, 20); // the keyboard acknowledges each packet
        }
        self.last = Some(c);
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        let Some(&(pid, name, keys)) = MODELS.iter().find(|m| d.vendor_id() == VID && m.0 == d.product_id()) else { continue };
        if d.usage_page() != 0xFF00 || d.interface_number() != 1 || !seen.insert(pid) { continue; }
        let mut cols: Vec<u8> = keys.iter().map(|k| k >> 3).collect();
        cols.dedup();
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => out.push(Detected::Ok(Box::new(AuraKb {
                dev, keys, last: None,
                info: Info {
                    name: name.into(), vendor: "ASUS".into(), kind: "Keyboard".into(), description: "ASUS Aura USB keyboard (wired / USB cable connection)".into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").chars().take(12).collect(),
                    zones: vec![Zone::fixed("Keys (columns)", 1, cols.len())], modes: vec![Mode::direct(-1)], min_frame_ms: 40, ..Default::default()
                },
                cols,
            }))),
            Err(e) => out.push(Detected::Err(format!("{name}: {e}"))),
        }
    }
    out
}
