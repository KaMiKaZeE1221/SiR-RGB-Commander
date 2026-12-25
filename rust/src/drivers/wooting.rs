//! Wooting keyboards (USB HID 31E3:xxxx), from OpenRGB's WootingKeyboardController.
//! The keyboard takes a 6 × 21 grid of colours as 16-bit R5G6B5, little-endian:
//!   V2 config interface (usage page 1337): 257-byte report 00 D0 DA 0B + grid
//!   V3 config interface (usage page FF55): 2046-byte report 04 D1 DA 0B + grid
//! Feature report 00 D0 DA <command> <4 params>: 21 starts host control, 20 hands lighting back to the keyboard.
//! Only the grid columns the model has are listed, row by row from the top left.
use super::{path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

struct Wooting { dev: HidDevice, info: Info, v3: bool, cols: usize, last: Option<Vec<Rgb>> }

impl Wooting {
    fn feature(&self, cmd: u8) { let _ = self.dev.send_feature_report(&[0x00, 0xD0, 0xDA, cmd, 0, 0, 0, 0]); }
}

fn rgb565(c: Rgb) -> u16 { ((c[0] as u16 & 0xF8) << 8) | ((c[1] as u16 & 0xFC) << 3) | (c[2] as u16 >> 3) }

impl Device for Wooting {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.feature(0x21); sleep_ms(50); self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let (len, head) = if self.v3 { (2046, [0x04u8, 0xD1, 0xDA, 0x0B]) } else { (257, [0x00u8, 0xD0, 0xDA, 0x0B]) };
        let mut b = vec![0u8; len];
        b[..4].copy_from_slice(&head);
        for (i, c) in colors.iter().enumerate() {
            let (row, col) = (i / self.cols, i % self.cols);
            if row >= 6 { break; }
            let at = 4 + (row * 21 + col) * 2;
            b[at..at + 2].copy_from_slice(&rgb565(*c).to_le_bytes());
        }
        let _ = self.dev.write(&b);
        self.last = Some(colors.to_vec());
    }
    fn close(&mut self) { self.feature(0x20); }
}

const MODELS: &[(u16, &str, usize)] = &[
    (0x1100, "Wooting One", 17), (0x1200, "Wooting Two", 21), (0x1210, "Wooting Two Lekker Edition", 21), (0x1220, "Wooting Two HE", 21),
    (0x1230, "Wooting Two HE (ARM)", 21), (0x1300, "Wooting 60HE", 14), (0x1310, "Wooting 60HE (ARM)", 14), (0x1320, "Wooting 60HE+", 14),
    (0x1340, "Wooting 60HE v2", 14), (0x1400, "Wooting 80HE", 17), (0x1510, "Wooting UwU RGB", 21),
];

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        if d.vendor_id() != 0x31E3 { continue; }
        let Some(&(_, name, cols)) = MODELS.iter().find(|m| m.0 == d.product_id() & 0xFFF0) else { continue };
        let v3 = match d.usage_page() { 0xFF55 => true, 0x1337 => false, _ => continue };
        if !seen.insert(path_of(d)) { continue; }
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => out.push(Detected::Ok(Box::new(Wooting { dev, v3, cols, last: None, info: Info {
                name: name.into(), vendor: "Wooting".into(), kind: "Keyboard".into(), description: format!("{name} (per-key grid, 6 rows × {cols})"),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                zones: vec![Zone::fixed("Keyboard", 1, 6 * cols)], modes: vec![Mode::direct(-1)], min_frame_ms: 20, ..Default::default()
            } }))),
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close Wootility first)"))),
        }
    }
    out
}
