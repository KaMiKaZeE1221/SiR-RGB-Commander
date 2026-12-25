//! ASRock Polychrome USB motherboards and the DeskMini LED strip (USB HID 26CE:01A2 / 01A6). From OpenRGB's
//! PolychromeUSBController: 65-byte reports (report id 0), each answered by a 64-byte reply.
//!   read config 14 00 <cfg>: cfg 02 = LED count per header (1E = absent), 03 = R/G swap bits, 01 = headers present
//!   write config 15 00 03 <bits> (R/G swap; switched off while streaming because it makes direct colours flash)
//!   direct colours: first chunk 10 00 FF E3 00 00 FF 00 + 18 LEDs, then 10 00 FF E4 + 19 LEDs each, byte 64 = 65.
//!   Colours are G R B (R G B on headers marked as swapped), all headers back to back.
//! Header sizes come from the board's own configuration and are not changed here.
use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const NAMES: [&str; 8] = ["RGB LED 1 Header", "RGB LED 2 Header", "Addressable Header 1", "Addressable Header 2", "PCH", "IO Cover", "PCB", "Addressable Header 3/Audio"];

struct Poly { dev: HidDevice, info: Info, swap: Vec<bool>, swap_bits: u8, pad: usize, last: Option<Vec<Rgb>> }

fn x(dev: &HidDevice, bytes: &[u8]) -> Vec<u8> { hid_write(dev, &[&[0u8][..], bytes].concat(), 65); hid_read(dev, 100) }

impl Device for Poly {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { x(&self.dev, &[0x15, 0x00, 0x03, 0x00]); self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let mut data = vec![];
        let mut k = 0;
        for (z, zone) in self.info.zones.iter().enumerate() {
            for c in colors.iter().skip(k).take(zone.leds) { if self.swap[z] { data.extend([c[0], c[1], c[2]]) } else { data.extend([c[1], c[0], c[2]]) } }
            k += zone.leds;
        }
        data.resize(self.pad * 3, 0);
        let mut first = true;
        let mut i = 0;
        while i < data.len() {
            let mut b = [0u8; 64];
            b[0] = 0x10; b[2] = 0xFF; b[63] = 0x65;
            let (off, cap) = if first { b[3] = 0xE3; b[6] = 0xFF; (8, 54) } else { b[3] = 0xE4; (4, 57) };
            let n = cap.min(data.len() - i);
            b[off..off + n].copy_from_slice(&data[i..i + n]);
            i += n;
            first = false;
            x(&self.dev, &b);
        }
        self.last = Some(colors.to_vec());
    }
    fn close(&mut self) { x(&self.dev, &[0x15, 0x00, 0x03, self.swap_bits]); }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    super::hid_find(ctx, 0x26CE, &[0x01A2, 0x01A6], None, None).into_iter().map(|d| {
        let strip = d.product_id() == 0x01A6;
        let name = if strip { "ASRock DeskMini Addressable LED Strip".to_string() } else { ctx.board_name.replacen("ASUS ", "ASRock ", 1) };
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                let read = |cfg: u8| x(&dev, &[0x14, 0x00, cfg]).get(4..).map(|s| s.to_vec()).unwrap_or_default();
                let counts = read(0x02);
                let swap_bits = *read(0x03).first().unwrap_or(&0);
                let present = *read(0x01).first().unwrap_or(&0);
                if counts.len() < 8 { return Detected::Err(format!("{name}: no reply from the lighting controller")); }
                let (mut zones, mut swap, mut pad) = (vec![], vec![], 8usize);
                for z in 0..8 {
                    if counts[z] == 0x1E || (present >> z) & 1 == 0 { continue; }
                    let n = counts[z] as usize;
                    let addressable = matches!(z, 2 | 3 | 7);
                    zones.push(Zone::fixed(NAMES[z], 1, n)); // sizes follow the board's configuration
                    pad += if addressable { 100 } else { n };
                    swap.push((swap_bits >> z) & 1 == 1);
                }
                Detected::Ok(Box::new(Poly { dev, swap, swap_bits, pad, last: None, info: Info {
                    name, vendor: "ASRock".into(), kind: "Motherboard".into(), description: "ASRock Polychrome USB lighting".into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones, modes: vec![Mode::direct(-1)], min_frame_ms: 50, ..Default::default()
                } }))
            }
            Err(e) => Detected::Err(format!("{name}: {e}")),
        }
    }).collect()
}
