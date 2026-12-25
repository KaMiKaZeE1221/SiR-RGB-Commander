//! Cooler Master ARGB controller (USB 2516:1011) and Small ARGB controller (2516:1000), 65-byte HID reports.
//! Protocol as documented by OpenRGB's CMARGBController / CMSmallARGBController (untested here):
//!   ARGB: direct on     00 80 01 01 02
//!         LED count     00 80 0D 02 <port bit> <count> 01
//!         colours       00 <seq|0x80 last> 07 <port 0..3> <count> RGB…, later packets 00 <seq> RGB…
//!         RGB header    00 80 01 03, then 00 80 04 05 10 00 FF R G B (static colour)
//!   Small: direct on    00 80 10 01 00 02, then 00 80 0B 02 01 FE 00 10 FF 00 00 00
//!         LED count     00 80 0D 02 01 <15 - count, at least 1> <count>
//!         colours       00 <seq|0x80 last> 10 02 FF <count> RGB…, later packets 00 <seq> RGB…
//! Both only accept these packets on the firmware versions OpenRGB lists (reported in the USB serial string).

use super::{hid_drain, hid_match, hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const VID: u16 = 0x2516;
const PID_ARGB: u16 = 0x1011;
const PID_SMALL: u16 = 0x1000;
const ARGB_FW: &[(&str, &str)] = &[("A202011171238", "0023"), ("A202105291658", "0028")];
const SMALL_FW: &str = "A202104052336";
const MAX_LEDS: usize = 48;
const PORT_BITS: [u8; 4] = [0x01, 0x02, 0x04, 0x08];

/// Splits RGB bytes over 65-byte reports: the first carries `head` before the data, later ones `00 <seq>` only.
fn packets(head: &[u8], rgb: &[u8]) -> Vec<[u8; 65]> {
    let mut out = vec![];
    let mut pos = 0;
    while pos < rgb.len() {
        let mut b = [0u8; 65];
        let seq = out.len() as u8;
        let start = if seq == 0 { b[2..2 + head.len()].copy_from_slice(head); 2 + head.len() } else { 2 };
        let n = (65 - start).min(rgb.len() - pos);
        b[start..start + n].copy_from_slice(&rgb[pos..pos + n]);
        pos += n;
        b[1] = seq | if pos >= rgb.len() { 0x80 } else { 0 };
        out.push(b);
    }
    out
}
fn stream(dev: &HidDevice, head: &[u8], rgb: &[u8]) { for b in packets(head, rgb) { let _ = dev.write(&b); } }

fn rgb_bytes(c: &[Rgb]) -> Vec<u8> { c.iter().flat_map(|x| [x[0], x[1], x[2]]).collect() }

struct Argb { dev: HidDevice, info: Info, last: Option<Vec<Rgb>>, direct: bool }

impl Device for Argb {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; self.direct = false; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        if !self.direct { hid_write(&self.dev, &[0x00, 0x80, 0x01, 0x01, 0x02], 65); self.direct = true; }
        let mut k = 0;
        for p in 0..4 {
            let n = self.info.zones[p].leds;
            let c: Vec<Rgb> = (0..n).map(|i| colors.get(k + i).copied().unwrap_or([0, 0, 0])).collect();
            k += n;
            if n > 0 { stream(&self.dev, &[0x07, p as u8, n as u8], &rgb_bytes(&c)); }
        }
        let c = colors.get(k).copied().unwrap_or([0, 0, 0]);
        hid_write(&self.dev, &[0x00, 0x80, 0x01, 0x03], 65);
        hid_write(&self.dev, &[0x00, 0x80, 0x04, 0x05, 0x10, 0x00, 0xFF, c[0], c[1], c[2]], 65);
        self.last = Some(colors.to_vec());
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        if zone >= 4 { return false; }
        let n = count.min(MAX_LEDS);
        self.info.zones[zone].leds = n;
        hid_write(&self.dev, &[0x00, 0x80, 0x0D, 0x02, PORT_BITS[zone], n as u8, 0x01], 65);
        self.last = None;
        true
    }
}

struct SmallArgb { dev: HidDevice, info: Info, last: Option<Vec<Rgb>>, direct: bool }

impl Device for SmallArgb {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; self.direct = false; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        if !self.direct {
            hid_drain(&self.dev, 16);
            hid_write(&self.dev, &[0x00, 0x80, 0x10, 0x01, 0x00, 0x02], 65);
            hid_write(&self.dev, &[0x00, 0x80, 0x0B, 0x02, 0x01, 0xFE, 0x00, 0x10, 0xFF, 0x00, 0x00, 0x00], 65);
            hid_read(&self.dev, 250);
            self.direct = true;
        }
        let n = self.info.zones[0].leds;
        if n > 0 {
            let c: Vec<Rgb> = (0..n).map(|i| colors.get(i).copied().unwrap_or([0, 0, 0])).collect();
            stream(&self.dev, &[0x10, 0x02, 0xFF, n as u8], &rgb_bytes(&c));
        }
        self.last = Some(colors.to_vec());
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        if zone != 0 { return false; }
        let n = count.min(MAX_LEDS);
        self.info.zones[0].leds = n;
        let fill = if n < 0x0F { 0x0F - n as u8 } else { 0x01 };
        hid_write(&self.dev, &[0x00, 0x80, 0x0D, 0x02, 0x01, fill, n as u8], 65);
        self.last = None;
        true
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = vec![];
    for d in ctx.hid.device_list() {
        if d.vendor_id() != VID || (d.product_id() != PID_ARGB && d.product_id() != PID_SMALL) { continue; }
        if !hid_match(d, 0, 0xFF00, 1) || seen.contains(&path_of(d)) { continue; }
        seen.push(path_of(d));
        let small = d.product_id() == PID_SMALL;
        let name = if small { "Cooler Master Small ARGB" } else { "Cooler Master ARGB" };
        let serial = d.serial_number().unwrap_or("").to_string();
        let version = if small { (serial == SMALL_FW).then(|| "0012".to_string()) } else { ARGB_FW.iter().find(|f| f.0 == serial).map(|f| f.1.to_string()) };
        let Some(version) = version else {
            out.push(Detected::Err(format!("{name}: firmware {serial} is not supported (OpenRGB lists only the versions it was verified on)")));
            continue;
        };
        let dev = match ctx.hid.open_path(d.path()) { Ok(x) => x, Err(e) => { out.push(Detected::Err(format!("{name}: {e}"))); continue; } };
        let zones = if small { vec![Zone::sized("Addressable RGB Header 1", 0, 0, MAX_LEDS)] } else {
            let mut z: Vec<Zone> = (1..=4).map(|i| Zone::sized(&format!("Addressable RGB Header {i}"), 0, 0, MAX_LEDS)).collect();
            z.push(Zone::fixed("RGB Header", 0, 1));
            z
        };
        let info = Info {
            name: name.into(), vendor: "Cooler Master".into(), kind: "LED Controller".into(),
            description: "Cooler Master addressable RGB controller (untested)".into(), location: format!("HID: {}", path_of(d)),
            serial: String::new(), version, zones, modes: vec![Mode::direct(-1)], min_frame_ms: 40, ..Default::default()
        };
        out.push(Detected::Ok(if small { Box::new(SmallArgb { dev, info, last: None, direct: false }) } else { Box::new(Argb { dev, info, last: None, direct: false }) }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn argb_packets() {
        let rgb: Vec<u8> = (0..30u8).flat_map(|i| [i, i, i]).collect(); // 90 bytes
        let p = packets(&[0x07, 2, 30], &rgb);
        assert_eq!(p.len(), 2);
        assert_eq!(&p[0][..6], &[0x00, 0x00, 0x07, 0x02, 30, 0]);
        assert_eq!(p[1][1], 0x81);
        assert_eq!(p[1][2], rgb[60]);
    }
}
