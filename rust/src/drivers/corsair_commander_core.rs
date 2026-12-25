//! Corsair Commander Core / Commander Core XT (USB HID, usage page 0xFF42).
//! Protocol as documented by OpenRGB's CorsairCommanderCoreController:
//!   command packet : 00 08 <cmd0 cmd1> <data...>  (97, 65, 385 or 1025 bytes depending on model)
//!   software mode  : 01 03 / 00 02     hardware mode: 01 03 / 00 01
//!   write endpoint : 0D 00 <ep> (open), 06 00 <len+2> 00 00 <type> <data> (first), 07 00 <data> (more), 05 01 (close)
//!   colours        : endpoint 22 00, type 12 00, RGB per LED; fan ports padded to 34 LEDs each
//! The controller falls back to its own lighting without data, so an unchanged frame is re-sent every 2 s.
//! Another program that talks to the controller (iCUE, HWiNFO, Fan Control and other monitoring tools) can put it
//! back into its own lighting mode for a moment, which shows as a flicker; the short re-send keeps that brief.

use super::{hid_read, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

const VID: u16 = 0x1B1C;
const MODELS: &[(u16, &str)] = &[
    (0x0C1C, "Corsair Commander Core"), (0x0C32, "Corsair Commander Core"), (0x0C1D, "Corsair Commander Core"),
    (0x0C3C, "Corsair Commander Core"), (0x0C3D, "Corsair Commander Core"), (0x0C3E, "Corsair Commander Core"),
    (0x0C2A, "Corsair Commander Core XT"),
];
const XT: u16 = 0x0C2A;
const FAN_PORTS: usize = 6;
const FAN_MAX: usize = 34;

const KEEPALIVE: Duration = Duration::from_secs(2);

struct Cc { dev: HidDevice, info: Info, xt: bool, packet: usize, external: usize, last: Option<Vec<Rgb>>, sent: Instant, timeouts: u32 }

impl Cc {
    fn cmd(&mut self, cmd: [u8; 2], data: &[u8]) -> Option<Vec<u8>> {
        let mut b = vec![0u8; self.packet];
        b[1] = 0x08; b[2] = cmd[0]; b[3] = cmd[1];
        for (i, x) in data.iter().enumerate() { if 4 + i < b.len() { b[4 + i] = *x; } }
        while !hid_read(&self.dev, 0).is_empty() {}
        let _ = self.dev.write(&b);
        let end = Instant::now() + Duration::from_millis(500);
        while Instant::now() < end {
            let r = hid_read(&self.dev, end.saturating_duration_since(Instant::now()).as_millis().max(1) as i32);
            if r.is_empty() { break; }
            if r[0] == 0x00 { return Some(r.get(3..).map(|s| s.to_vec()).unwrap_or_default()); }
        }
        // A missing reply usually means another program is using the controller at the same time.
        self.timeouts += 1;
        if self.timeouts == 1 || self.timeouts % 100 == 0 {
            crate::applog::log(&format!("{}: no reply to command {:02X} {:02X} ({} so far); is iCUE or a monitoring tool using it?", self.info.name, cmd[0], cmd[1], self.timeouts));
        }
        None
    }
    fn write_ep(&mut self, ep: [u8; 2], kind: [u8; 2], data: &[u8]) {
        self.cmd([0x0D, 0x00], &ep);
        let first = data.len().min(self.packet - 10);
        let len = data.len() + 2;
        let mut f = vec![(len & 0xFF) as u8, (len >> 8) as u8, 0, 0, kind[0], kind[1]];
        f.extend_from_slice(&data[..first]);
        self.cmd([0x06, 0x00], &f);
        let mut o = first;
        while o < data.len() { let e = (o + self.packet - 4).min(data.len()); self.cmd([0x07, 0x00], &data[o..e]); o = e; }
        self.cmd([0x05, 0x01], &[]);
    }
    fn led_counts(&mut self) -> Vec<usize> {
        self.cmd([0x0D, 0x00], &[0x20, 0x00]);
        let r = self.cmd([0x08, 0x00], &[]);
        self.cmd([0x05, 0x01], &[]);
        let Some(r) = r else { return vec![] };
        let n = (*r.get(2).unwrap_or(&0) as usize).min(8);
        (0..n).map(|i| ((*r.get(i * 4 + 6).unwrap_or(&0) as usize) << 8) | *r.get(i * 4 + 5).unwrap_or(&0) as usize).collect()
    }
    /// Every fan port in "QL fan" mode (34 LEDs, the most a port takes); on the XT the extra RGB header
    /// is enabled when it has LEDs. Then software control.
    fn set_ports(&mut self) {
        let mut b = [0u8; 15];
        b[0] = 0x07;
        let (mut start, mut stop) = (3, 15);
        if self.xt { if self.external > 0 { b[1] = 1; b[2] = 1; } else { start = 2; stop = 14; } } else { b[1] = 0x01; b[2] = 0x08; }
        let mut i = start; while i < stop { b[i] = 0x01; b[i + 1] = 0x06; i += 2; }
        self.write_ep([0x1E, 0x00], [0x0D, 0x00], &b);
        if self.xt && self.external > 0 { let mut a = [0u8; 15]; a[0] = 0x07; a[1] = self.external as u8; self.write_ep([0x1D, 0x00], [0x0C, 0x00], &a); }
        self.cmd([0x01, 0x03], &[0x00, 0x02]);
    }
    fn send(&mut self, colors: &[Rgb]) {
        let mut data = vec![];
        let mut k = 0;
        for (zi, z) in self.info.zones.iter().enumerate() {
            for _ in 0..z.leds { let c = colors.get(k).copied().unwrap_or([0, 0, 0]); k += 1; data.extend_from_slice(&c); }
            if zi > 0 { for _ in z.leds..FAN_MAX { data.extend_from_slice(&[0, 0, 0]); } }
        }
        self.write_ep([0x22, 0x00], [0x12, 0x00], &data);
        self.sent = Instant::now();
    }
}

impl Device for Cc {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) && self.sent.elapsed() < KEEPALIVE { return; }
        self.last = Some(colors.to_vec());
        self.send(colors);
    }
    fn idle(&mut self) { if let Some(c) = self.last.clone() { if self.sent.elapsed() > KEEPALIVE { self.send(&c); } } }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(z) = self.info.zones.get_mut(zone) else { return false };
        if z.min == z.max { return false; }
        z.leds = count.clamp(z.min, z.max);
        if self.xt && zone == 0 { self.external = z.leds; self.set_ports(); }
        self.last = None;
        true
    }
    fn close(&mut self) { self.cmd([0x01, 0x03], &[0x00, 0x01]); } // back to the controller's own lighting
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for d in ctx.hid.device_list() {
        let Some(&(pid, name)) = MODELS.iter().find(|m| d.vendor_id() == VID && m.0 == d.product_id()) else { continue };
        if d.usage_page() != 0xFF42 { continue; }
        let r = (|| -> Result<Cc, String> {
            let dev = ctx.hid.open_path(d.path()).map_err(|e| e.to_string())?;
            let xt = pid == XT;
            let mut c = Cc { dev, info: Info::default(), xt, packet: if pid == 0x0C32 { 65 } else if xt { 385 } else { 97 }, external: 0, last: None, sent: Instant::now(), timeouts: 0 };
            let v = c.cmd([0x02, 0x13], &[]).ok_or("no reply (is iCUE running? close it first)")?;
            let version = format!("v{}.{}.{}", v.first().unwrap_or(&0), v.get(1).unwrap_or(&0), v.get(2).unwrap_or(&0));
            if pid == 0x0C1C && v.first() == Some(&1) { c.packet = 1025; }
            c.set_ports();
            let counts = c.led_counts();
            let mut zones = vec![];
            if xt { zones.push(Zone::sized("RGB Header", 0, 0, 204)); }
            else { let n = counts.first().copied().filter(|n| *n > 0).unwrap_or(24); zones.push(Zone::fixed("Pump", 1, n)); }
            let fans: Vec<usize> = if xt { counts.iter().skip(if counts.len() > FAN_PORTS { 1 } else { 0 }).copied().collect() } else { counts.iter().skip(1).copied().collect() };
            for i in 0..FAN_PORTS { zones.push(Zone::sized(&format!("Fan Port {}", i + 1), fans.get(i).copied().unwrap_or(0).min(FAN_MAX), 0, FAN_MAX)); }
            c.info = Info {
                name: name.into(), vendor: "Corsair".into(), kind: "LED Controller".into(), description: "Corsair Commander Core fan / RGB hub".into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(), version, zones, modes: vec![Mode::direct(-1)],
                min_frame_ms: 33, ..Default::default()
            };
            Ok(c)
        })();
        out.push(match r { Ok(c) => Detected::Ok(Box::new(c)), Err(e) => Detected::Err(format!("{name}: {e}")) });
    }
    out
}
