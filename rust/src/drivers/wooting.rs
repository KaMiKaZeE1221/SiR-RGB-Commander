//! Wooting keyboards (USB HID 31E3:xxxx, and 03EB:FF01 / FF02 on V1 firmware), from OpenRGB's WootingKeyboardController.
//! The keyboard takes a 6 × 21 grid of colours as 16-bit R5G6B5, little-endian:
//!   V2 config interface (usage page 1337): 257-byte report 00 D0 DA 0B + grid
//!   V3 config interface (usage page FF55): 2046-byte report 04 D1 DA 0B + grid
//! Feature report 00 D0 DA <command> <4 params>: 21 starts host control, 20 hands lighting back to the keyboard.
//! V1 firmware (Wooting One / Two before the 31E3 IDs, 03EB:FF01 / FF02, usage page 1337) takes raw LED driver memory instead:
//!   five 129-byte reports 00 D0 DA 0B <driver> <register 00/60> + 96 bytes (R, then G at +10, B at +20 in each block), CRC-16 CCITT at the end.
//! Only the grid columns the model has are listed, row by row from the top left.
use super::{path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

struct Wooting { dev: HidDevice, info: Info, v3: bool, v1: bool, cols: usize, last: Option<Vec<Rgb>> }

/// V1 firmware: LED driver index of each spot in the 6 × 21 grid (FF = no key).
const V1_LED: [[u8; 21]; 6] = [
    [0, 255, 11, 12, 23, 24, 36, 47, 85, 84, 49, 48, 59, 61, 73, 81, 80, 113, 114, 115, 116],
    [2, 1, 14, 13, 26, 25, 35, 38, 37, 87, 86, 95, 51, 63, 75, 72, 74, 96, 97, 98, 99],
    [3, 4, 15, 16, 27, 28, 39, 42, 40, 88, 89, 52, 53, 71, 76, 83, 77, 102, 103, 104, 100],
    [5, 6, 17, 18, 29, 30, 41, 46, 44, 90, 93, 54, 57, 65, 255, 255, 255, 105, 106, 107, 255],
    [9, 8, 19, 20, 31, 34, 32, 45, 43, 91, 92, 55, 255, 66, 255, 78, 255, 108, 109, 110, 101],
    [10, 22, 21, 255, 255, 255, 33, 255, 255, 255, 94, 58, 67, 68, 70, 79, 82, 255, 111, 112, 255],
];
const V1_PWM: [u8; 24] = [0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D];

fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data { crc ^= (b as u16) << 8; for _ in 0..8 { crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 }; } }
    crc
}

impl Wooting {
    fn feature(&self, cmd: u8) { let _ = self.dev.send_feature_report(&[0x00, 0xD0, 0xDA, cmd, 0, 0, 0, 0]); }
    fn send_v1(&self, colors: &[Rgb]) {
        let mut parts = [[0u8; 96]; 5];
        for (i, c) in colors.iter().enumerate() {
            let (row, col) = (i / self.cols, i % self.cols);
            if row >= 6 { break; }
            let led = V1_LED[row][col];
            if led > 116 { continue; }
            let p = &mut parts[led as usize / 24];
            let at = V1_PWM[led as usize % 24] as usize;
            p[at] = c[0]; p[at + 0x10] = c[1]; p[at + 0x20] = c[2];
        }
        for (n, part) in parts.iter().enumerate() {
            let mut b = [0u8; 129];
            b[1] = 0xD0; b[2] = 0xDA; b[3] = 0x0B; b[4] = (n / 2) as u8; b[5] = if n % 2 == 1 { 96 } else { 0 };
            b[6..102].copy_from_slice(part);
            let crc = crc16_ccitt(&b[..127]);
            b[127] = crc as u8; b[128] = (crc >> 8) as u8;
            let _ = self.dev.write(&b);
        }
    }
}

fn rgb565(c: Rgb) -> u16 { ((c[0] as u16 & 0xF8) << 8) | ((c[1] as u16 & 0xFC) << 3) | (c[2] as u16 >> 3) }

impl Device for Wooting {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.feature(0x21); sleep_ms(50); self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        if self.v1 { self.send_v1(colors); self.last = Some(colors.to_vec()); return; }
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

/// Boards still on V1 firmware enumerate with Atmel's vendor ID.
const V1_MODELS: &[(u16, &str, usize)] = &[(0xFF01, "Wooting One (Legacy)", 17), (0xFF02, "Wooting Two (Legacy)", 21)];

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        let v1 = d.vendor_id() == 0x03EB;
        let found = if v1 { V1_MODELS.iter().find(|m| m.0 == d.product_id()) } else if d.vendor_id() == 0x31E3 { MODELS.iter().find(|m| m.0 == d.product_id() & 0xFFF0) } else { None };
        let Some(&(_, name, cols)) = found else { continue };
        let v3 = match d.usage_page() { 0xFF55 if !v1 => true, 0x1337 => false, _ => continue };
        if !seen.insert(path_of(d)) { continue; }
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => out.push(Detected::Ok(Box::new(Wooting { dev, v3, v1, cols, last: None, info: Info {
                name: name.into(), vendor: "Wooting".into(), kind: "Keyboard".into(), description: format!("{name} (per-key grid, 6 rows × {cols})"),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                zones: vec![Zone::fixed("Keyboard", 1, 6 * cols)], modes: vec![Mode::direct(-1)], min_frame_ms: 20, ..Default::default()
            } }))),
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close Wootility first)"))),
        }
    }
    out
}
