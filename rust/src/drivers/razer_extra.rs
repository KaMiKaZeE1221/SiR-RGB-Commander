//! Razer devices outside the main Chroma report family (razer.rs), from OpenRGB's Razer Kraken, Kraken V3 / V4,
//! Hanbo and addressable controllers (USB HID 1532:xxxx).
//!   Kraken 7.1 Chroma / V2 / Ultimate: 37-byte output report 04 40 <length> <address hi> <address lo> <data>;
//!     the colour goes to address 1189 and 01 (static on) to the effect address (1008 or 172D).
//!   Kraken V3 family: 15-byte report 40 <command>: 01 … 0F 08 selects direct, 02 … FF brightness, 03 00 RGB… colours.
//!   Kraken V4 family: 64-byte report 02 00 60 … <size> 0F 03 <wireless 80/00> 00 00 00 00 <last LED> RGB….
//!   Hanbo Chroma: 65-byte reports, 82 / 80 set up direct control, then 32 (pump) or 40 (fans) 01 07 00 00 00 00 <zone> GRB….
//!   Chroma Addressable RGB Controller: 320-byte feature reports on interface 1, 04 (84 for channel 6) <ch> <ch> 00 4F + 80 × RGB;
//!     channel sizes and brightness go through the standard 90-byte Razer reports on interface 0 (0F 08 / 0F 04).
use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

#[derive(Clone, Copy, PartialEq)]
enum K { Kraken(u16), V3(usize), V4(usize, u8), Hanbo }

// pid, name, protocol, interface, usage page, usage, zones
const MODELS: &[(u16, &str, K, i32, u16, u16, &[(&str, usize)])] = &[
    (0x0504, "Razer Kraken 7.1 Chroma", K::Kraken(0x1008), 3, 0x0C, 0x01, &[("Headset", 1)]),
    (0x0510, "Razer Kraken 7.1 V2", K::Kraken(0x172D), 3, 0x0C, 0x01, &[("Headset", 1)]),
    (0x0527, "Razer Kraken Ultimate", K::Kraken(0x172D), 3, 0x0C, 0x01, &[("Headset", 1)]),
    (0x0560, "Razer Kraken Kitty Black Edition V2", K::V3(4), 3, 0x0C, 0x01, &[("Headset Left", 1), ("Headset Right", 1), ("Cat ears", 2)]),
    (0x0533, "Razer Kraken V3 HyperSense", K::V3(1), 3, 0x0C, 0x01, &[("Headset", 1)]),
    (0x0537, "Razer Kraken V3 X", K::V3(1), 3, 0x0C, 0x01, &[("Headset", 1)]),
    (0x0549, "Razer Kraken V3", K::V3(1), 3, 0x0C, 0x01, &[("Headset", 1)]),
    (0x0554, "Razer Kraken Kitty V2 Pro", K::V3(4), 3, 0x0C, 0x01, &[("Left Cat Ear", 1), ("Right Cat Ear", 1), ("Left Logo", 1), ("Right Logo", 1)]),
    (0x056B, "Razer Kraken V4 (Wired)", K::V4(9, 0x00), 5, 0xFF14, 0x01, &[("Headset", 9)]),
    (0x056C, "Razer Kraken V4 (Wireless)", K::V4(9, 0x80), 5, 0xFF14, 0x01, &[("Headset", 9)]),
    (0x0587, "Razer Kraken Kitty V3 Pro (Wired)", K::V4(10, 0x00), 5, 0xFF14, 0x01, &[("Headset", 9), ("Ears", 1)]),
    (0x0588, "Razer Kraken Kitty V3 Pro (Wireless)", K::V4(10, 0x80), 5, 0xFF14, 0x01, &[("Headset", 9), ("Ears", 1)]),
    (0x0F35, "Razer Hanbo Chroma", K::Hanbo, 0, 0xFF00, 0x01, &[("Pump", 16), ("Fan 1", 18), ("Fan 2", 18), ("Fan 3", 18)]),
];

struct Rz { dev: HidDevice, info: Info, k: K, last: Option<Vec<Rgb>> }

impl Rz {
    fn kraken(&self, len: u8, addr: u16, data: &[u8]) {
        let mut b = vec![0x04, 0x40, len, (addr >> 8) as u8, addr as u8];
        b.extend_from_slice(data);
        hid_write(&self.dev, &b, 37);
    }
    fn hanbo(&self, cmd: u8, args: &[u8], reply: bool) {
        let mut b = vec![0x00, cmd];
        b.extend_from_slice(args);
        hid_write(&self.dev, &b, 65);
        if reply { let _ = hid_read(&self.dev, 2); }
    }
}

impl Device for Rz {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) {
        match self.k {
            K::V3(_) => {
                hid_write(&self.dev, &[0x40, 0x01, 0x00, 0x0F, 0x08], 15);
                hid_write(&self.dev, &[0x40, 0x02, 0x00, 0x00, 0xFF], 15);
            }
            K::Hanbo => {
                self.hanbo(0x82, &[0x01], true);
                self.hanbo(0x80, &[0x01, 0x00, 0x01], true);
                self.hanbo(0x80, &[0x01, 0x01, 0x01], true);
                self.hanbo(0x82, &[0x01], true);
            }
            _ => {}
        }
        self.last = None;
    }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let c = |i: usize| colors.get(i).copied().unwrap_or([0, 0, 0]);
        match self.k {
            K::Kraken(mode_addr) => {
                let x = c(0);
                self.kraken(3, 0x1189, &x);
                self.kraken(1, mode_addr, &[0x01]);
            }
            K::V3(n) => {
                let mut b = vec![0x40, 0x03, 0x00];
                for i in 0..n { b.extend(c(i)); }
                hid_write(&self.dev, &b, 15);
            }
            K::V4(n, wireless) => {
                let mut b = vec![0u8; 64];
                b[0] = 0x02; b[2] = 0x60; b[6] = (5 + 3 * n) as u8; b[7] = 0x0F; b[8] = 0x03; b[9] = wireless;
                b[14] = (n - 1) as u8;
                for i in 0..n { b[15 + i * 3..18 + i * 3].copy_from_slice(&c(i)); }
                let _ = self.dev.write(&b);
            }
            K::Hanbo => {
                let mut at = 0;
                for (z, &(_, n)) in [("Pump", 16usize), ("Fan 1", 18), ("Fan 2", 18), ("Fan 3", 18)].iter().enumerate() {
                    let mut a = vec![0x01, 0x07, 0x00, 0x00, 0x00, 0x00, z as u8];
                    for i in 0..n { let x = c(at + i); a.extend([x[1], x[0], x[2]]); }
                    at += n;
                    self.hanbo(if z == 0 { 0x32 } else { 0x40 }, &a, false);
                    sleep_ms(2);
                }
            }
        }
        self.last = Some(colors.to_vec());
    }
}

// ------------------------------------------------------------------ addressable controller

const ARGB_PID: u16 = 0x0F1F;
const ARGB_LEDS: usize = 80;

struct Argb { ctl: HidDevice, data: HidDevice, info: Info, sized: bool, last: Option<Vec<Rgb>> }

impl Argb {
    /// Standard Razer 90-byte report (transaction id 3F) on interface 0.
    fn report(&self, class: u8, cmd: u8, args: &[u8]) {
        let mut b = [0u8; 91];
        b[2] = 0x3F; b[6] = args.len() as u8; b[7] = class; b[8] = cmd;
        b[9..9 + args.len()].copy_from_slice(args);
        b[89] = b[3..89].iter().fold(0, |a, x| a ^ x);
        let _ = self.ctl.send_feature_report(&b);
        sleep_ms(1);
    }
    fn send_sizes(&self) {
        let mut a = vec![0x06u8];
        for (i, z) in self.info.zones.iter().enumerate() { let n = z.leds as u8; a.push(if n == 0 { i as u8 + 1 } else { 0x19 }); a.push(n); }
        self.report(0x0F, 0x08, &a);
    }
}

impl Device for Argb {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) {
        self.send_sizes();
        self.sized = true;
        for led_id in 0x1A..=0x1Fu8 { self.report(0x0F, 0x04, &[0x00, led_id, 0xFF]); }
        self.last = None;
    }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        if !self.sized { self.send_sizes(); self.sized = true; }
        let mut at = 0;
        for ch in 0..6usize {
            let n = self.info.zones[ch].leds;
            let mut b = vec![0u8; 321];
            b[1] = if ch < 5 { 0x04 } else { 0x84 }; b[2] = ch as u8; b[3] = ch as u8; b[5] = (ARGB_LEDS - 1) as u8;
            for i in 0..n { let x = colors.get(at + i).copied().unwrap_or([0, 0, 0]); b[6 + i * 3..9 + i * 3].copy_from_slice(&x); }
            at += n;
            let _ = self.data.send_feature_report(&b);
            sleep_ms(1);
        }
        self.last = Some(colors.to_vec());
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(z) = self.info.zones.get_mut(zone) else { return false };
        z.leds = count.clamp(z.min, z.max);
        self.send_sizes();
        self.last = None;
        true
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        if d.vendor_id() != 0x1532 { continue; }
        let Some(&(_, name, k, iface, page, usage, zones)) = MODELS.iter().find(|m| m.0 == d.product_id()) else { continue };
        if d.interface_number() != iface || d.usage_page() != page || d.usage() != usage || !seen.insert(path_of(d)) { continue; }
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => out.push(Detected::Ok(Box::new(Rz { dev, k, last: None, info: Info {
                name: name.into(), vendor: "Razer".into(), kind: if k == K::Hanbo { "Cooler" } else { "Headset" }.into(), description: name.into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                zones: zones.iter().map(|z| Zone::fixed(z.0, if z.1 > 1 { 1 } else { 0 }, z.1)).collect(),
                modes: vec![Mode::direct(-1)], min_frame_ms: if k == K::Hanbo { 40 } else { 33 }, ..Default::default()
            } }))),
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close Razer Synapse first)"))),
        }
    }
    // The addressable controller needs both its interfaces.
    let list: Vec<_> = ctx.hid.device_list().filter(|d| d.vendor_id() == 0x1532 && d.product_id() == ARGB_PID).collect();
    let mut i0: Vec<_> = list.iter().filter(|d| d.interface_number() == 0).collect();
    let mut i1: Vec<_> = list.iter().filter(|d| d.interface_number() == 1).collect();
    i0.dedup_by_key(|d| path_of(d)); i1.dedup_by_key(|d| path_of(d));
    for (a, b) in i0.iter().zip(i1.iter()) {
        let name = "Razer Chroma Addressable RGB Controller";
        match (ctx.hid.open_path(a.path()), ctx.hid.open_path(b.path())) {
            (Ok(ctl), Ok(data)) => out.push(Detected::Ok(Box::new(Argb { ctl, data, sized: false, last: None, info: Info {
                name: name.into(), vendor: "Razer".into(), kind: "LED Strip".into(), description: format!("{name} (6 channels, up to {ARGB_LEDS} LEDs each)"),
                location: format!("HID: {}", path_of(a)), serial: a.serial_number().unwrap_or("").into(),
                zones: (1..=6).map(|i| Zone::sized(&format!("Channel {i}"), 0, 0, ARGB_LEDS)).collect(),
                modes: vec![Mode::direct(-1)], min_frame_ms: 33, ..Default::default()
            } }))),
            (Err(e), _) | (_, Err(e)) => out.push(Detected::Err(format!("{name}: {e} (close Razer Synapse first)"))),
        }
    }
    out
}
