//! Corsair Lighting Node Pro / Lighting Node Core / Commander Pro / LS100 / LT100 / 1000D / SPEC OMEGA (USB HID).
//! Protocol as documented by OpenRGB's CorsairLightingNodeController:
//!   65-byte output reports (report id 0), each answered by a 17-byte input report (read, not checked)
//!   firmware 02 · port state 38 <ch> 02 (software) / 01 (hardware) · direct 32 <ch> <start> <count> <R|G|B> <bytes…>
//!   commit 33 FF. Colours go as three planar packets (all red, all green, all blue) of up to 50 LEDs.
//! The node returns to its own lighting after about 20 s without data, so a commit is re-sent every 5 s.
//! The controller cannot report what is plugged in, so each channel's LED count is set on the Devices page.

use super::{hid_read, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

const VID: u16 = 0x1B1C;
const MODELS: &[(u16, &str, usize)] = &[
    (0x0C0B, "Corsair Lighting Node Pro", 2),
    (0x0C1A, "Corsair Lighting Node Core", 1),
    (0x0C10, "Corsair Commander Pro", 2),
    (0x0C1E, "Corsair LS100 Lighting Kit", 1),
    (0x0C23, "Corsair LT100", 2),
    (0x1D00, "Corsair 1000D Obsidian", 2),
    (0x1D04, "Corsair SPEC OMEGA RGB", 2),
];
const MAX_LEDS: usize = 204;

struct Node { dev: HidDevice, info: Info, last: Option<Vec<Rgb>>, sent: Instant }

impl Node {
    fn xfer(&self, bytes: &[u8]) -> Vec<u8> {
        let mut b = [0u8; 65];
        b[1..1 + bytes.len()].copy_from_slice(bytes);
        let _ = self.dev.write(&b);
        hid_read(&self.dev, 15)
    }
    fn send(&mut self, colors: &[Rgb]) {
        let mut k = 0;
        for (ch, z) in self.info.zones.iter().enumerate() {
            let n = z.leds;
            if n == 0 { continue; }
            let leds = &colors[k.min(colors.len())..(k + n).min(colors.len())];
            k += n;
            self.xfer(&[0x38, ch as u8, 0x02]);
            let mut start = 0;
            while start < leds.len() {
                let cnt = (leds.len() - start).min(50);
                for c in 0..3u8 {
                    let mut p = vec![0x32, ch as u8, start as u8, cnt as u8, c];
                    p.extend(leds[start..start + cnt].iter().map(|l| l[c as usize]));
                    self.xfer(&p);
                }
                start += cnt;
            }
        }
        self.xfer(&[0x33, 0xFF]);
        self.sent = Instant::now();
    }
}

impl Device for Node {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.last = Some(colors.to_vec());
        self.send(colors);
    }
    fn idle(&mut self) { if self.last.is_some() && self.sent.elapsed() > Duration::from_secs(5) { self.xfer(&[0x33, 0xFF]); self.sent = Instant::now(); } }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(z) = self.info.zones.get_mut(zone) else { return false };
        z.leds = count.clamp(z.min, z.max);
        self.last = None;
        true
    }
    fn close(&mut self) { for ch in 0..self.info.zones.len() { self.xfer(&[0x38, ch as u8, 0x01]); } } // back to its own lighting
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = vec![];
    for d in ctx.hid.device_list() {
        if d.vendor_id() != VID { continue; }
        let Some(&(pid, name, channels)) = MODELS.iter().find(|m| m.0 == d.product_id()) else { continue };
        let id = (pid, d.serial_number().unwrap_or("").to_string());
        if seen.contains(&id) { continue; }
        seen.push(id);
        let r = (|| -> Result<Node, String> {
            let dev = ctx.hid.open_path(d.path()).map_err(|e| e.to_string())?;
            let mut n = Node { dev, info: Info::default(), last: None, sent: Instant::now() };
            let mut v = n.xfer(&[0x02]);
            if v.is_empty() { v = n.xfer(&[0x02]); }
            if v.is_empty() { return Err("no reply (is iCUE running? close it first)".into()); }
            // Some reports come back with the report id first.
            let o = if v.len() >= 4 && v[0] == 0 { 1 } else { 0 };
            let version = format!("{}.{}.{}", v.get(o).unwrap_or(&0), v.get(o + 1).unwrap_or(&0), v.get(o + 2).unwrap_or(&0));
            let zones = (0..channels).map(|i| Zone::sized(&format!("RGB Channel {}", i + 1), 0, 0, MAX_LEDS)).collect();
            n.info = Info {
                name: name.into(), vendor: "Corsair".into(), kind: "LED Controller".into(), description: "Corsair Lighting Node / Commander Pro RGB channels".into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(), version, zones, modes: vec![Mode::direct(-1)],
                min_frame_ms: 33, ..Default::default()
            };
            Ok(n)
        })();
        out.push(match r { Ok(n) => Detected::Ok(Box::new(n)), Err(e) => Detected::Err(format!("{name}: {e}")) });
    }
    out
}
