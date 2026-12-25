//! Lian Li Uni Hub SL / AL / SL V2 / AL V2 / SL Infinity (USB HID 0CF2:A100-A105, interface 1, usage page FF72).
//! From OpenRGB's LianLiUniHub*Controller. Every packet starts with E0; colours are R B G.
//!   SL:          activate E0 10 32 <ch*16+fans>; colours E0 3<ch> + 64 LEDs; commit E0 1<ch> 01 02 00 00 (static)
//!   SL V2 / AL V2 / SL Infinity: start E0 10 60 ...; colours E0 3<ch> + 16 LEDs per fan; commit E0 1<ch> 01 02 00 00
//!   AL:          per fan 8 fan LEDs then 12 edge LEDs; fan data on 3<2ch>, edge data on 3<2ch+1>, start E0 10 40 <ch+1> <fans>
//! The hubs limit bright white to protect the LEDs; the same limits as Lian Li's software are applied here.
//! The hub cannot report how many fans are connected, so each channel's LED count is set on the Devices page.
use super::{hid_find, hid_write, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

#[derive(Clone, Copy, PartialEq)]
enum Kind { Sl, Al, V2, Infinity }

const MODELS: &[(u16, &str, Kind)] = &[
    (0xA100, "Lian Li Uni Hub - SL", Kind::Sl),
    (0xA101, "Lian Li Uni Hub - AL", Kind::Al),
    (0xA102, "Lian Li Uni Hub - SL Infinity", Kind::Infinity),
    (0xA103, "Lian Li Uni Hub - SL V2", Kind::V2),
    (0xA104, "Lian Li Uni Hub - AL V2", Kind::V2),
    (0xA105, "Lian Li Uni Hub - SL V2 v0.5", Kind::V2),
];

struct Hub { dev: HidDevice, info: Info, kind: Kind, last: Option<Vec<Rgb>> }

fn limit(c: Rgb, kind: Kind) -> [u8; 3] {
    let sum = c[0] as f32 + c[1] as f32 + c[2] as f32;
    let k = match kind {
        Kind::Al if c[0] > 153 && c[0] == c[1] && c[1] == c[2] => 153.0 / c[0] as f32,
        Kind::V2 | Kind::Infinity if sum > 460.0 => 460.0 / sum,
        _ => 1.0,
    };
    let s = |v: u8| (v as f32 * k) as u8;
    [s(c[0]), s(c[2]), s(c[1])] // R B G
}

impl Hub {
    fn w(&self, bytes: &[u8], len: usize) { hid_write(&self.dev, bytes, len); sleep_ms(5); }
    fn commit(&self, target: u8, len: usize) { self.w(&[0xE0, 0x10 + target, 0x01, 0x02, 0x00, 0x00], len); }
    fn channel(&self, ch: usize, leds: &[Rgb]) {
        let ch8 = ch as u8;
        match self.kind {
            Kind::Sl => {
                let fans = leds.len().div_ceil(16).max(1) as u8;
                self.w(&[0xE0, 0x10, 0x32, 0x10 * ch8 + fans], 11);
                let mut p = vec![0xE0, 0x30 + ch8];
                for i in 0..64 { p.extend(leds.get(i).map_or([0; 3], |c| limit(*c, self.kind))); }
                self.w(&p, p.len());
                self.commit(ch8, 11);
            }
            Kind::V2 | Kind::Infinity => {
                let fans = leds.len().div_ceil(16).max(1);
                let start = if self.kind == Kind::V2 { vec![0xE0, 0x10, 0x60, (ch8 << 4) + fans as u8] } else { vec![0xE0, 0x10, 0x60, 1 + ch8 / 2, 0x04] };
                self.w(&start, if self.kind == Kind::V2 { 353 } else { 65 });
                let mut p = vec![0xE0, 0x30 + ch8];
                for i in 0..fans * 16 { p.extend(leds.get(i).map_or([0; 3], |c| limit(*c, self.kind))); }
                self.w(&p, 353);
                self.commit(ch8, if self.kind == Kind::V2 { 353 } else { 65 });
            }
            Kind::Al => {
                let fans = leds.len().div_ceil(20).max(1);
                let (mut fan, mut edge) = (vec![0xE0, 0x30 + ch8 * 2], vec![0xE0, 0x31 + ch8 * 2]);
                for f in 0..fans {
                    for i in 0..20 {
                        let c = leds.get(f * 20 + i).map_or([0; 3], |c| limit(*c, self.kind));
                        if i < 8 { fan.extend(c) } else { edge.extend(c) }
                    }
                }
                for (data, part) in [(fan, 0u8), (edge, 1)] {
                    self.w(&[0xE0, 0x10, 0x40, ch8 + 1, fans as u8], 65);
                    self.w(&data, 146);
                    self.commit(ch8 * 2 + part, 65);
                }
            }
        }
    }
}

impl Device for Hub {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) {
        if self.kind == Kind::Sl { self.w(&[0xE0, 0x10, 0x34], 11); } // channels not merged
        self.last = None;
    }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let mut k = 0;
        for ch in 0..self.info.zones.len() {
            let n = self.info.zones[ch].leds;
            if n > 0 { self.channel(ch, &colors[k.min(colors.len())..(k + n).min(colors.len())]); }
            k += n;
        }
        self.last = Some(colors.to_vec());
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(z) = self.info.zones.get_mut(zone) else { return false };
        z.leds = count.clamp(z.min, z.max);
        self.last = None;
        true
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let pids: Vec<u16> = MODELS.iter().map(|m| m.0).collect();
    hid_find(ctx, 0x0CF2, &pids, Some(1), Some(0xFF72)).into_iter().map(|d| {
        let &(_, name, kind) = MODELS.iter().find(|m| m.0 == d.product_id()).unwrap();
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                let (channels, max) = match kind { Kind::Sl => (4, 64), Kind::Al => (4, 80), Kind::V2 => (4, 96), Kind::Infinity => (8, 96) };
                let zones = (0..channels).map(|i| Zone::sized(&format!("Channel {}", i + 1), 0, 0, max)).collect();
                Detected::Ok(Box::new(Hub { dev, kind, last: None, info: Info {
                    name: name.into(), vendor: "Lian Li".into(), kind: "Cooler".into(), description: "Lian Li Uni Hub fan controller".into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones, modes: vec![Mode::direct(-1)], min_frame_ms: 50, ..Default::default()
                } }))
            }
            Err(e) => Detected::Err(format!("{name}: {e} (close L-Connect first)")),
        }
    }).collect()
}
