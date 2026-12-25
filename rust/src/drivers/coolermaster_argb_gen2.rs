//! Cooler Master ARGB Gen 2 A1 / A1 V2 / A1 Mini controllers (USB 2516:0173, 01C9, 01CB; interface 1, usage page 0xFF01).
//! Protocol as documented by OpenRGB's CMARGBGen2A1Controller (untested here). Commands are 65-byte reports
//! 00 80 <cmd> <01 read | 02 write> <payload…>; replies 80 <cmd> 03 <payload…>.
//!   firmware 0xB4 · port generation 0x0B <port bit> → generation (00 Gen2, 01 Gen1)
//!   Gen1 geometry 0x06 <port bit> [<a> <b>] · Gen2 topology 0x07 <port bit> → count, then (mask, LEDs) pairs
//!   realtime on/off 0x01 <01|00>; realtime colours are three reports per target, resent every 40 ms:
//!   00 00 09 <port bit> <sub> 3C RGB[0..59] · 00 01 09 RGB[59..121] · 00 82 09 RGB[121..180]
//! Gen2 ports show one fixed zone per connected device; Gen1 ports have a settable LED count (6..60).

use super::{hid_drain, hid_match, hid_read, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

const VID: u16 = 0x2516;
const MODELS: &[(u16, &str, usize)] = &[
    (0x0173, "Cooler Master ARGB Gen 2 A1", 3),
    (0x01C9, "Cooler Master ARGB Gen 2 A1 V2", 3),
    (0x01CB, "Cooler Master ARGB Gen 2 A1 Mini", 1),
];
const PAGE: u8 = 0x80;
const READ: u8 = 0x01;
const WRITE: u8 = 0x02;
const TARGET_MAX: usize = 60;
const GEN1_MIN: usize = 6;

/// One zone: (port, subtarget mask; 0 for a Gen1 port).
#[derive(Clone, Copy)]
struct Target { port: usize, sub: u8 }

struct Gen2 { dev: HidDevice, info: Info, targets: Vec<Target>, realtime: bool, frames: Vec<[u8; 183]>, last: Option<Vec<Rgb>>, sent: Instant }

/// Sends a command and waits for its reply; `want` must match the reply payload start.
fn command(dev: &HidDevice, cmd: u8, op: u8, payload: &[u8], want: &[u8]) -> Option<Vec<u8>> {
    hid_drain(dev, 32);
    let mut b = [0u8; 65];
    b[1] = PAGE; b[2] = cmd; b[3] = op;
    b[4..4 + payload.len()].copy_from_slice(payload);
    dev.write(&b).ok()?;
    let end = Instant::now() + Duration::from_millis(150);
    while Instant::now() < end {
        let r = hid_read(dev, end.saturating_duration_since(Instant::now()).as_millis().max(1) as i32);
        let off = if r.len() > 1 && r[0] == 0 && r[1] == PAGE { 1 } else if !r.is_empty() && r[0] == PAGE { 0 } else { continue };
        let c = &r[off..];
        if c.len() < 3 || c[1] != cmd || c.get(3..3 + want.len()) != Some(want) { continue; }
        return if c[2] == 0x03 { Some(c.to_vec()) } else { None };
    }
    None
}

/// (count, LEDs per device) the controller is given for a Gen1 port with `n` LEDs.
fn gen1_factors(n: usize) -> Option<(u8, u8)> {
    if !(GEN1_MIN..=TARGET_MAX).contains(&n) { return None; }
    let a = TARGET_MAX.div_ceil(n);
    let b = TARGET_MAX / a;
    Some((a as u8, b as u8))
}

/// The three realtime reports for one target (data padded to 60 LEDs).
fn frame_reports(port_bit: u8, sub: u8, rgb: &[u8; 180]) -> [[u8; 65]; 3] {
    let mut r = [[0u8; 65]; 3];
    r[0][2] = 0x09; r[0][3] = port_bit; r[0][4] = sub; r[0][5] = TARGET_MAX as u8;
    r[0][6..65].copy_from_slice(&rgb[0..59]);
    r[1][1] = 0x01; r[1][2] = 0x09; r[1][3..65].copy_from_slice(&rgb[59..121]);
    r[2][1] = 0x82; r[2][2] = 0x09; r[2][3..62].copy_from_slice(&rgb[121..180]);
    r
}

impl Gen2 {
    fn send_frame(&self, port_bit: u8, sub: u8, rgb: &[u8; 180]) {
        for r in frame_reports(port_bit, sub, rgb) { let _ = self.dev.write(&r); sleep_ms(2); }
    }
    fn enter_realtime(&mut self) -> bool {
        if command(&self.dev, 0x01, WRITE, &[0x01], &[0x01]).is_none() { return false; }
        let black = [0u8; 180];
        for _ in 0..2 { self.send_frame(0xFF, 0xFF, &black); }
        let t = Instant::now();
        if command(&self.dev, 0x01, WRITE, &[0x01], &[0x01]).is_none() { return false; }
        for _ in 0..5 { self.send_frame(0xFF, 0xFF, &black); }
        let wait = Duration::from_millis(104).saturating_sub(t.elapsed());
        std::thread::sleep(wait);
        self.realtime = true;
        true
    }
    fn exit_realtime(&mut self) {
        if !self.realtime { return; }
        sleep_ms(10);
        for _ in 0..2 {
            if command(&self.dev, 0x01, WRITE, &[0x00], &[0x00]).is_some() { break; }
            sleep_ms(10);
        }
        self.realtime = false;
    }
    fn resend(&mut self) {
        for f in self.frames.clone() {
            let mut rgb = [0u8; 180];
            rgb.copy_from_slice(&f[3..]);
            self.send_frame(f[0], f[1], &rgb);
        }
        self.sent = Instant::now();
    }
}

impl Device for Gen2 {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() != Some(colors) {
            let mut frames = vec![];
            let mut k = 0;
            for (z, t) in self.info.zones.iter().zip(&self.targets) {
                let n = z.leds.min(TARGET_MAX);
                let mut f = [0u8; 183];
                f[0] = 1 << t.port; f[1] = t.sub;
                for i in 0..n { let c = colors.get(k + i).copied().unwrap_or([0, 0, 0]); f[3 + i * 3..6 + i * 3].copy_from_slice(&c); }
                k += z.leds;
                if n > 0 { frames.push(f); }
            }
            self.frames = frames;
            self.last = Some(colors.to_vec());
        }
        if !self.realtime && !self.enter_realtime() { return; }
        self.resend();
    }
    /// The controller drops back to its own effects unless realtime colours keep arriving.
    fn easing(&self) -> bool { self.realtime && !self.frames.is_empty() }
    fn tick(&mut self) { if self.sent.elapsed() >= Duration::from_millis(40) { self.resend(); } }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(t) = self.targets.get(zone).copied() else { return false };
        if t.sub != 0 { return false; }
        let n = count.clamp(GEN1_MIN, TARGET_MAX);
        let Some((a, b)) = gen1_factors(n) else { return false };
        self.exit_realtime();
        let bit = 1u8 << t.port;
        if command(&self.dev, 0x06, WRITE, &[bit, a, b], &[bit, a, b]).is_none() { return false; }
        self.info.zones[zone].leds = n;
        self.last = None;
        true
    }
    fn close(&mut self) { self.exit_realtime(); }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = vec![];
    for d in ctx.hid.device_list() {
        if d.vendor_id() != VID { continue; }
        let Some(&(_, name, ports)) = MODELS.iter().find(|m| m.0 == d.product_id()) else { continue };
        if !hid_match(d, 1, 0xFF01, 1) || seen.contains(&path_of(d)) { continue; }
        seen.push(path_of(d));
        let dev = match ctx.hid.open_path(d.path()) { Ok(x) => x, Err(e) => { out.push(Detected::Err(format!("{name}: {e}"))); continue; } };
        let version = command(&dev, 0xB4, READ, &[], &[]).map(|r| format!("0x{:04X}", r[3] as u16 | (r.get(4).copied().unwrap_or(0) as u16) << 8)).unwrap_or_default();
        let mut zones = vec![];
        let mut targets = vec![];
        for port in 0..ports {
            let bit = 1u8 << port;
            let Some(g) = command(&dev, 0x0B, READ, &[bit], &[bit]) else { continue };
            if g.get(4) == Some(&0x01) {
                let lpd = command(&dev, 0x06, READ, &[bit], &[bit]).and_then(|r| r.get(5).copied()).unwrap_or(0) as usize;
                let n = if lpd == 0 { GEN1_MIN } else { lpd.clamp(GEN1_MIN, TARGET_MAX) };
                zones.push(Zone::sized(&format!("Port {} (Gen1)", port + 1), n, GEN1_MIN, TARGET_MAX));
                targets.push(Target { port, sub: 0 });
            } else if let Some(t) = command(&dev, 0x07, READ, &[bit], &[bit]) {
                let count = (*t.get(4).unwrap_or(&0) as usize).min(5);
                for i in 0..count {
                    let (Some(&mask), Some(&leds)) = (t.get(5 + i * 2), t.get(6 + i * 2)) else { break };
                    if mask == 0 || leds == 0 { continue; }
                    let sub = 8 - mask.leading_zeros();
                    zones.push(Zone::fixed(&format!("Port {}, Gen2 Subport {sub}", port + 1), 1, (leds as usize).min(TARGET_MAX)));
                    targets.push(Target { port, sub: mask });
                }
            }
        }
        if zones.is_empty() { out.push(Detected::Err(format!("{name}: no reply to the port query (is MasterPlus running? close it first)"))); continue; }
        let info = Info {
            name: name.into(), vendor: "Cooler Master".into(), kind: "LED Controller".into(),
            description: "Cooler Master ARGB Gen 2 controller (untested)".into(), location: format!("HID: {}", path_of(d)),
            serial: d.serial_number().unwrap_or("").into(), version, zones, modes: vec![Mode::direct(-1)], min_frame_ms: 40, ..Default::default()
        };
        out.push(Detected::Ok(Box::new(Gen2 { dev, info, targets, realtime: false, frames: vec![], last: None, sent: Instant::now() })));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gen1_layout_factors() {
        assert_eq!(gen1_factors(60), Some((1, 60)));
        assert_eq!(gen1_factors(24), Some((3, 20)));
        assert_eq!(gen1_factors(5), None);
    }
    #[test]
    fn realtime_reports() {
        let mut rgb = [0u8; 180];
        for (i, b) in rgb.iter_mut().enumerate() { *b = i as u8; }
        let r = frame_reports(0x02, 0x04, &rgb);
        assert_eq!(&r[0][..7], &[0, 0, 0x09, 0x02, 0x04, 60, 0]);
        assert_eq!(r[0][64], 58);
        assert_eq!(&r[1][..4], &[0, 0x01, 0x09, 59]);
        assert_eq!(&r[2][..4], &[0, 0x82, 0x09, 121]);
        assert_eq!(r[2][61], 179);
    }
}
