//! Nollie 1/8/16/32-channel ARGB controllers and Prism8 (USB HID, VIDs 16D2 / 16D5 / 3061). From OpenRGB's NollieController.
//!   High-speed models (32CH / 16CH): one 1025-byte report per channel, <ch> <flag> <count hi> <count lo> then G R B,
//!     channels sent in ascending hardware order; channels 15 and 31 carry flags 1 / 2 and are always sent.
//!   Other models: 65-byte reports <packet id> + 21 LEDs (R G B; G R B on the 1CH / 8CH / Prism8), packet id =
//!     packet + channel * interval, then FF to show the frame.
//!   1CH: FE 03 <count lo> <count hi> sets the strip length. 32CH: 80 <0|1> switches the channel-27 power output
//!     (off when more than 20 LEDs are on that channel).
//! The controller cannot report what is connected, so each channel's LED count is set on the Devices page.
use super::{hid_write, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const DFLT: [u8; 32] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31];
const CH32: [u8; 32] = [5, 4, 3, 2, 1, 0, 15, 14, 26, 27, 28, 29, 30, 31, 8, 9, 19, 18, 17, 16, 7, 6, 25, 24, 23, 22, 21, 20, 13, 12, 11, 10];
const CH16: [u8; 32] = [19, 18, 17, 16, 24, 25, 26, 27, 20, 21, 22, 23, 31, 30, 29, 28, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
const N16: [u8; 32] = [3, 2, 1, 0, 8, 9, 10, 11, 4, 5, 6, 7, 15, 14, 13, 12, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31];

// vid, pid, name, channels, LEDs per channel, channel map, interface (-1 any)
const MODELS: &[(u16, u16, &str, usize, usize, &[u8; 32], i32)] = &[
    (0x3061, 0x4714, "Nollie 32CH", 32, 256, &CH32, -1), (0x3061, 0x4716, "Nollie 16CH", 16, 256, &CH16, -1),
    (0x16D2, 0x1F01, "Nollie 8CH", 8, 126, &DFLT, -1), (0x16D2, 0x1F11, "Nollie 1CH", 1, 630, &DFLT, -1),
    (0x16D2, 0x1616, "Nollie 28 12", 1, 42, &DFLT, -1), (0x16D2, 0x1617, "Nollie 28 L1", 8, 525, &DFLT, -1), (0x16D2, 0x1618, "Nollie 28 L2", 8, 525, &DFLT, -1),
    (0x16D5, 0x4714, "Nollie 32CH", 32, 256, &CH32, -1), (0x16D5, 0x4716, "Nollie 16CH", 16, 256, &N16, -1),
    (0x16D5, 0x1F01, "Nollie 8CH", 8, 126, &DFLT, -1), (0x16D5, 0x1F11, "Nollie 1CH", 1, 630, &DFLT, -1),
    (0x16D5, 0x2A32, "Nollie 32CH", 32, 256, &CH32, 0), (0x16D5, 0x2A16, "Nollie 16CH", 16, 256, &N16, 0),
    (0x16D5, 0x2A08, "Nollie 8CH", 8, 126, &DFLT, 2), (0x16D5, 0x2C08, "Prism8", 8, 126, &DFLT, 2), (0x16D5, 0x2A01, "Nollie 1CH", 1, 630, &DFLT, 2),
];

struct Nollie { dev: HidDevice, info: Info, pid: u16, map: &'static [u8; 32], last: Option<Vec<Rgb>> }

impl Nollie {
    fn high_speed(&self) -> bool { matches!(self.pid, 0x4714 | 0x4716 | 0x2A32 | 0x2A16) }
    fn grb(&self) -> bool { self.high_speed() || matches!(self.pid, 0x1F01 | 0x1F11 | 0x2A08 | 0x2A01 | 0x2C08) }
    fn interval(&self) -> usize { match self.pid { 0x1616 => 2, 0x1F01 | 0x2A08 | 0x2C08 => 6, 0x1F11 | 0x2A01 => 30, _ => 25 } }
}

impl Device for Nollie {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let mut per_zone = vec![];
        let mut k = 0;
        for z in &self.info.zones { per_zone.push(&colors[k.min(colors.len())..(k + z.leds).min(colors.len())]); k += z.leds; }
        let px = |c: &Rgb| if self.grb() { [c[1], c[0], c[2]] } else { *c };
        if self.high_speed() {
            let mut order: Vec<(u8, usize)> = per_zone.iter().enumerate()
                .filter(|(z, l)| !l.is_empty() || matches!(self.map[*z], 15 | 31)).map(|(z, _)| (self.map[z], z)).collect();
            order.sort();
            for (ch, z) in order {
                let leds = per_zone[z];
                let mut b = vec![0u8, ch, if ch == 15 { 1 } else if ch == 31 { 2 } else { 0 }, (leds.len() / 256) as u8, (leds.len() % 256) as u8];
                for c in leds { b.extend(px(c)); }
                hid_write(&self.dev, &b, 1025);
                if ch == 15 || ch == 31 { sleep_ms(8); }
            }
        } else {
            for (z, leds) in per_zone.iter().enumerate() {
                for (p, chunk) in leds.chunks(21).enumerate() {
                    let mut b = vec![0u8, (p + z * self.interval()) as u8];
                    for c in chunk { b.extend(px(c)); }
                    hid_write(&self.dev, &b, 65);
                }
            }
            hid_write(&self.dev, &[0x00, 0xFF], 65);
        }
        self.last = Some(colors.to_vec());
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(z) = self.info.zones.get_mut(zone) else { return false };
        z.leds = count.clamp(z.min, z.max);
        let n = z.leds;
        if matches!(self.pid, 0x1F11 | 0x2A01) { hid_write(&self.dev, &[0x00, 0xFE, 0x03, (n & 0xFF) as u8, (n >> 8) as u8], 65); }
        if self.pid == 0x4714 && zone == 26 { hid_write(&self.dev, &[0x00, 0x80, if n > 20 { 0 } else { 1 }], 65); }
        self.last = None;
        true
    }
}

fn channel_name(i: usize) -> String {
    if i > 27 { format!("Channel EXT {}", i - 27) } else if i > 21 { format!("Channel GPU {}", i - 21) } else if i > 15 { format!("Channel ATX {}", i - 15) } else { format!("Channel {}", i + 1) }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for d in ctx.hid.device_list() {
        let Some(&(_, pid, name, channels, max, map, iface)) = MODELS.iter().find(|m| m.0 == d.vendor_id() && m.1 == d.product_id()) else { continue };
        if (iface >= 0 && d.interface_number() != iface) || !seen.insert((d.vendor_id(), pid, d.serial_number().unwrap_or("").to_string())) { continue; }
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                let zones = (0..channels).map(|i| Zone::sized(&channel_name(i), 0, 0, max)).collect();
                out.push(Detected::Ok(Box::new(Nollie { dev, pid, map, last: None, info: Info {
                    name: name.into(), vendor: "Nollie".into(), kind: "LED Controller".into(), description: format!("{name} ARGB controller"),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones, modes: vec![Mode::direct(-1)], min_frame_ms: 33, ..Default::default()
                } })));
            }
            Err(e) => out.push(Detected::Err(format!("{name}: {e}"))),
        }
    }
    out
}
