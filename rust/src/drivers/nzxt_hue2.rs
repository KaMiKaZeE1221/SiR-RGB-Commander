//! NZXT Hue 2 family: Hue 2, Hue 2 Ambient, Smart Device V2, RGB & Fan Controller, RGB Controller, Kraken X3 / 2024
//! and NZXT motherboards (USB HID). Protocol as documented by OpenRGB's NZXTHue2Controller:
//!   firmware 10 01 → 11 01 (version at 0x11..0x13) · accessories 20 03 → 21 03 (type ids from 0x0F, 6 per channel)
//!   direct (64-byte models) 22 10|11 <1<<ch> 00 <GRB × up to 20>, then apply 22 A0 <1<<ch> …
//!   direct (Kraken 2024 Plus, 512-byte) 26 14 <1<<ch> <1<<ch> <GRB × up to 40>
//! LED counts come from the accessories the controller reports on each channel (up to 40 per channel).

use super::{hid_read, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

const VID: u16 = 0x1E71;
/// pid, name, rgb channels, 512-byte protocol
const MODELS: &[(u16, &str, usize, bool)] = &[
    (0x2001, "NZXT Hue 2", 4, false),
    (0x2002, "NZXT Hue 2 Ambient", 2, false),
    (0x2005, "NZXT Hue 2 Motherboard", 2, false), (0x200B, "NZXT Hue 2 Motherboard", 2, false),
    (0x2006, "NZXT Smart Device V2", 2, false), (0x200D, "NZXT Smart Device V2", 2, false), (0x200F, "NZXT Smart Device V2", 2, false),
    (0x2007, "NZXT Kraken X3", 3, false), (0x2014, "NZXT Kraken X3 RGB", 3, false),
    (0x3012, "NZXT Kraken 2024 Elite RGB", 2, false),
    (0x3014, "NZXT Kraken 2024 Plus", 1, true),
    (0x2009, "NZXT RGB & Fan Controller", 2, false), (0x2010, "NZXT RGB & Fan Controller", 2, false), (0x200E, "NZXT RGB & Fan Controller", 2, false),
    (0x2011, "NZXT RGB & Fan Controller", 6, false), (0x2019, "NZXT RGB & Fan Controller", 6, false), (0x2020, "NZXT RGB & Fan Controller", 6, false),
    (0x201F, "NZXT RGB & Fan Controller", 6, false), (0x2022, "NZXT RGB & Fan Controller 2024", 6, false),
    (0x201B, "NZXT B650E Motherboard", 6, false),
    (0x2012, "NZXT RGB Controller", 3, false), (0x2021, "NZXT RGB Controller", 3, false),
];
const MAX_LEDS: usize = 40;

fn accessory_leds(t: u8) -> usize {
    match t {
        0x01 | 0x04 | 0x0A => 10, 0x02 | 0x05 | 0x0B | 0x0C | 0x10 | 0x17 | 0x18 | 0x19 => 8, 0x06 => 6, 0x08 => 14, 0x09 => 15,
        0x11 => 1, 0x13 | 0x14 => 18, 0x15 | 0x16 => 20, 0x1C => 16, 0x1D | 0x1E | 0x1F | 0x2A => 24, _ => 0,
    }
}

struct Hue { dev: HidDevice, info: Info, big: bool, last: Option<Vec<Rgb>> }

impl Hue {
    fn packet(&self) -> usize { if self.big { 512 } else { 64 } }
    fn write(&self, bytes: &[u8]) {
        let mut b = vec![0u8; self.packet()];
        b[..bytes.len()].copy_from_slice(bytes);
        let _ = self.dev.write(&b);
        if self.big { for _ in 0..5 { let r = hid_read(&self.dev, 100); if r.is_empty() || (r[0] == 0xFF && r.get(1) == Some(&0x01)) { break; } } }
    }
    /// Sends a request and waits for the reply that starts with `want`.
    fn ask(&self, req: [u8; 2], want: [u8; 2], ms: u64) -> Option<Vec<u8>> {
        super::hid_drain(&self.dev, 64);
        let mut b = vec![0u8; self.packet()];
        b[0] = req[0]; b[1] = req[1];
        let _ = self.dev.write(&b);
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let r = hid_read(&self.dev, end.saturating_duration_since(Instant::now()).as_millis().max(1) as i32);
            if r.len() >= 2 && r[0] == want[0] && r[1] == want[1] { return Some(r); }
        }
        None
    }
}

impl Device for Hue {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.last = Some(colors.to_vec());
        let mut k = 0;
        for ch in 0..self.info.zones.len() {
            let n = self.info.zones[ch].leds;
            if n == 0 { continue; }
            let grb: Vec<u8> = (0..n).flat_map(|i| { let c = colors.get(k + i).copied().unwrap_or([0, 0, 0]); [c[1], c[0], c[2]] }).collect();
            k += n;
            let m = 1u8 << ch;
            if self.big {
                let mut p = vec![0x26, 0x14, m, m];
                p.extend_from_slice(&grb[..grb.len().min(MAX_LEDS * 3)]);
                self.write(&p);
                continue;
            }
            for (g, chunk) in grb.chunks(60).take(2).enumerate() {
                let mut p = vec![0x22, 0x10 | g as u8, m, 0x00];
                p.extend_from_slice(chunk);
                self.write(&p);
            }
            let mut a = [0u8; 16];
            a[0] = 0x22; a[1] = 0xA0; a[2] = m; a[4] = 0x01; a[7] = 0x28; a[10] = 0x80; a[12] = 0x32; a[15] = 0x01;
            self.write(&a);
        }
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(z) = self.info.zones.get_mut(zone) else { return false };
        z.leds = count.clamp(z.min, z.max);
        self.last = None;
        true
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = vec![];
    for d in ctx.hid.device_list() {
        if d.vendor_id() != VID { continue; }
        let Some(&(pid, name, channels, big)) = MODELS.iter().find(|m| m.0 == d.product_id()) else { continue };
        let id = (pid, d.serial_number().unwrap_or("").to_string());
        if seen.contains(&id) { continue; }
        seen.push(id);
        let r = (|| -> Result<Hue, String> {
            let dev = ctx.hid.open_path(d.path()).map_err(|e| e.to_string())?;
            let mut h = Hue { dev, info: Info::default(), big, last: None };
            let fw = h.ask([0x10, 0x01], [0x11, 0x01], 1500).ok_or("no reply (is NZXT CAM running? close it first)")?;
            let version = format!("{}.{}.{}", fw.get(0x11).unwrap_or(&0), fw.get(0x12).unwrap_or(&0), fw.get(0x13).unwrap_or(&0));
            let list = h.ask([0x20, 0x03], [0x21, 0x03], 3000).unwrap_or_default();
            let mut zones = vec![];
            for ch in 0..channels {
                let mut leds: usize = (0..6).map(|s| accessory_leds(*list.get(0x0F + 6 * ch + s).unwrap_or(&0))).sum();
                if big && leds == 0 { leds = 24; }
                let zname = if pid == 0x2007 || pid == 0x2014 { ["RGB Header", "Ring", "Logo"][ch].to_string() } else if big { "Fans".into() } else { format!("Channel {}", ch + 1) };
                zones.push(Zone::sized(&zname, leds.min(MAX_LEDS), 0, MAX_LEDS));
            }
            h.info = Info {
                name: name.into(), vendor: "NZXT".into(), kind: "LED Controller".into(), description: "NZXT Hue 2 / Smart Device RGB channels".into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(), version, zones, modes: vec![Mode::direct(-1)],
                min_frame_ms: 33, ..Default::default()
            };
            Ok(h)
        })();
        out.push(match r { Ok(h) => Detected::Ok(Box::new(h)), Err(e) => Detected::Err(format!("{name}: {e}")) });
    }
    out
}
