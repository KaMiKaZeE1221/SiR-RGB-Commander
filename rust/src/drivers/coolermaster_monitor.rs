//! Cooler Master GM27-FQS / GM34-CWQ ARGB monitors (USB 2516:01BB, 01BF) and the GD160 ARGB gaming desk (2516:01A9);
//! interface 0, usage page 0xFF00. Protocol as documented by OpenRGB's CMMonitorController / CMGD160Controller (untested here):
//!   software control 80 07 02 <side> 00 <01 on | 00 off> (monitor: side 02; desk: sides 01 front and 02 back)
//!   colours, 7 reports per side: 00 07 02 <side> <mode byte> <brightness byte> RGB[0..58], then <01..05, 86> RGB…
//!   (monitor mode/brightness bytes 01 80, desk 01 FF).

use super::{hid_match, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const VID: u16 = 0x2516;
const MONITOR_LEDS: usize = 47;
const DESK_LEDS: usize = 96;
const SIDE_BYTES: usize = 436;

struct Panel { dev: HidDevice, info: Info, desk: bool, software: bool, last: Option<Vec<Rgb>> }

/// The 7 colour reports for one side.
fn side_reports(side: u8, mode_byte: u8, bright_byte: u8, rgb: &[u8; SIDE_BYTES]) -> Vec<[u8; 65]> {
    let mut out = vec![];
    let mut off = 0;
    for i in 0..7u8 {
        let mut b = [0u8; 65];
        b[1] = if i < 6 { i } else { 0x86 };
        if i == 0 {
            b[2] = 0x07; b[3] = 0x02; b[4] = side; b[5] = mode_byte; b[6] = bright_byte;
            b[7..65].copy_from_slice(&rgb[off..off + 58]);
            off += 58;
        } else {
            b[2..65].copy_from_slice(&rgb[off..off + 63]);
            off += 63;
        }
        out.push(b);
    }
    out
}

impl Panel {
    fn sides(&self) -> &'static [u8] { if self.desk { &[1, 2] } else { &[2] } }
    fn software_mode(&mut self, on: bool) {
        for &s in self.sides() { hid_write(&self.dev, &[0x00, 0x80, 0x07, 0x02, s, 0x00, on as u8], 65); }
        self.software = on;
    }
}

impl Device for Panel {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        let per = if self.desk { DESK_LEDS } else { MONITOR_LEDS };
        let total = per * self.sides().len();
        let c: Vec<Rgb> = (0..total).map(|i| colors.get(i).copied().unwrap_or([0, 0, 0])).collect();
        if self.last.as_ref() == Some(&c) { return; }
        if !self.software { self.software_mode(true); }
        for (k, &side) in self.sides().iter().enumerate() {
            let mut rgb = [0u8; SIDE_BYTES];
            for i in 0..per { rgb[i * 3..i * 3 + 3].copy_from_slice(&c[k * per + i]); }
            let (m, b) = if self.desk { (0x01, 0xFF) } else { (0x01, 0x80) };
            for r in side_reports(side, m, b, &rgb) { let _ = self.dev.write(&r); }
        }
        self.last = Some(c);
    }
    fn close(&mut self) { if self.software { self.software_mode(false); } }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = vec![];
    for d in ctx.hid.device_list() {
        if d.vendor_id() != VID || !hid_match(d, 0, 0xFF00, 1) || seen.contains(&path_of(d)) { continue; }
        let (name, desk) = match d.product_id() {
            0x01BB => ("Cooler Master GM27-FQS ARGB Monitor", false),
            0x01BF => ("Cooler Master GM34-CWQ ARGB Monitor", false),
            0x01A9 => ("Cooler Master GD160 ARGB Gaming Desk", true),
            _ => continue,
        };
        seen.push(path_of(d));
        let dev = match ctx.hid.open_path(d.path()) { Ok(x) => x, Err(e) => { out.push(Detected::Err(format!("{name}: {e}"))); continue; } };
        if desk {
            // OpenRGB resets the desk's lighting state when it opens it.
            hid_write(&dev, &[0x00, 0x80, 0x11], 65);
            hid_write(&dev, &[0x00, 0x80, 0x0B, 0x01, 0x02], 65);
            hid_write(&dev, &[0x00, 0x80, 0x18, 0x01, 0x02], 65);
        }
        let zones = if desk { vec![Zone::fixed("Front Desk", 1, DESK_LEDS), Zone::fixed("Back Desk", 1, DESK_LEDS)] } else { vec![Zone::fixed("Monitor", 1, MONITOR_LEDS)] };
        out.push(Detected::Ok(Box::new(Panel {
            dev, desk, software: false, last: None,
            info: Info {
                name: name.into(), vendor: "Cooler Master".into(), kind: "Light".into(), description: format!("{name} lighting (untested)"),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(), zones, modes: vec![Mode::direct(-1)],
                min_frame_ms: 40, ..Default::default()
            },
        })));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn side_report_layout() {
        let mut rgb = [0u8; SIDE_BYTES];
        for (i, b) in rgb.iter_mut().enumerate() { *b = (i % 251) as u8; }
        let r = side_reports(2, 0x01, 0x80, &rgb);
        assert_eq!(r.len(), 7);
        assert_eq!(&r[0][..8], &[0, 0, 0x07, 0x02, 0x02, 0x01, 0x80, 0]);
        assert_eq!(r[1][1], 1);
        assert_eq!(r[1][2], rgb[58]);
        assert_eq!(r[6][1], 0x86);
        assert_eq!(r[6][64], rgb[435]);
    }
}
