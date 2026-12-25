//! Thermaltake Riing / Riing Quad / Riing Trio fan controllers (USB HID 264A). From OpenRGB's ThermaltakeRiing*Controller.
//! Init FE 33. Colours are G R B.
//!   Riing (1FA5-1FB5):  65-byte 32 52 <port> 18 <GRB x up to 20>, each answered by a reply
//!   Quad  (2260-2270, 232B): 193-byte 32 52 <port> 24 <GRB x up to 60>; re-sent every 3 s or the controller drops it
//!   Trio  (2135-2145):  65-byte 32 52 <port> 24 03 <chunk> 00 <GRB x 19>, at least two chunks per port
//! Five ports; the controller cannot report the fans, so each port's LED count is set on the Devices page.
use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Kind { Riing, Quad, Trio }

fn kind(pid: u16) -> Option<Kind> {
    match pid { 0x1FA5..=0x1FB5 => Some(Kind::Riing), 0x2260..=0x2270 | 0x232B => Some(Kind::Quad), 0x2135..=0x213F | 0x2141..=0x2145 => Some(Kind::Trio), _ => None }
}

struct Riing { dev: HidDevice, info: Info, kind: Kind, last: Option<Vec<Rgb>>, sent: Instant }

impl Riing {
    fn send(&mut self, colors: &[Rgb]) {
        let mut k = 0;
        for port in 0..self.info.zones.len() {
            let n = self.info.zones[port].leds;
            let leds = &colors[k.min(colors.len())..(k + n).min(colors.len())];
            k += n;
            if n == 0 { continue; }
            let grb: Vec<u8> = leds.iter().flat_map(|c| [c[1], c[0], c[2]]).collect();
            let p = port as u8 + 1;
            match self.kind {
                Kind::Riing => { hid_write(&self.dev, &[&[0x00, 0x32, 0x52, p, 0x18][..], &grb].concat(), 65); hid_read(&self.dev, 100); }
                Kind::Quad => hid_write(&self.dev, &[&[0x00, 0x32, 0x52, p, 0x24][..], &grb].concat(), 193),
                Kind::Trio => {
                    let chunks = grb.chunks(19 * 3).count().max(2);
                    for i in 0..chunks {
                        let part = grb.get(i * 57..((i + 1) * 57).min(grb.len())).unwrap_or(&[]);
                        hid_write(&self.dev, &[&[0x00, 0x32, 0x52, p, 0x24, 0x03, i as u8 + 1, 0x00][..], part].concat(), 65);
                    }
                }
            }
        }
        self.sent = Instant::now();
    }
}

impl Device for Riing {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.last = Some(colors.to_vec());
        self.send(colors);
    }
    fn idle(&mut self) {
        if self.kind != Kind::Riing && self.sent.elapsed() > Duration::from_secs(2) { if let Some(l) = self.last.clone() { self.send(&l); } }
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(z) = self.info.zones.get_mut(zone) else { return false };
        z.leds = count.clamp(z.min, z.max);
        self.last = None;
        true
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for d in ctx.hid.device_list() {
        if d.vendor_id() != 0x264A { continue; }
        let Some(kind) = kind(d.product_id()) else { continue };
        if !seen.insert(path_of(d)) { continue; }
        let (name, max) = match kind { Kind::Riing => ("Thermaltake Riing", 20), Kind::Quad => ("Thermaltake Riing Quad", 60), Kind::Trio => ("Thermaltake Riing Trio", 54) };
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                hid_write(&dev, &[0x00, 0xFE, 0x33], if kind == Kind::Quad { 193 } else { 65 });
                hid_read(&dev, 250);
                let zones = (0..5).map(|i| Zone::sized(&format!("Fan port {}", i + 1), 0, 0, max)).collect();
                out.push(Detected::Ok(Box::new(Riing { dev, kind, last: None, sent: Instant::now(), info: Info {
                    name: name.into(), vendor: "Thermaltake".into(), kind: "Cooler".into(), description: format!("{name} fan controller"),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones, modes: vec![Mode::direct(-1)], min_frame_ms: 50, ..Default::default()
                } })));
            }
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close TT RGB Plus first)"))),
        }
    }
    out
}
