//! Logitech G devices that speak HID++ 2.0, wired or through a LIGHTSPEED receiver.
//! 0x8070 "Color LED Effects" (G502 HERO, G403, G703, G903, G Pro ...) and
//! 0x8071 "RGB Effects" (G502 X PLUS ...). Any Logitech device is probed, so unknown models with these features work too.
//! The G633 / G635 / G733 / G935 headsets answer the same HID++ requests on their page FF43 (usage 0202) interface.

use super::{hid_read, path_of, Ctx};
use crate::device::{color_mode, flag, sleep_ms, Battery, Detected, Device, HwOpts, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const VID: u16 = 0x046D;
const NAMES: &[(u16, &str)] = &[
    (0xC08B, "G502 HERO Gaming Mouse"), (0xC08D, "G502 LIGHTSPEED (wired)"), (0xC332, "G502 Proteus Spectrum"), (0xC08F, "G403 HERO"),
    (0xC082, "G403 Wireless (wired)"), (0xC083, "G403 Prodigy"), (0xC087, "G703 (wired)"), (0xC090, "G703 HERO (wired)"),
    (0xC086, "G903 (wired)"), (0xC091, "G903 HERO (wired)"), (0xC084, "G203 Prodigy"), (0xC092, "G203 LIGHTSYNC"), (0xC085, "G Pro Gaming Mouse"), (0xC088, "G Pro Wireless (wired)"),
    (0xC095, "G502 X PLUS (wired)"), (0xC098, "G502 X LIGHTSPEED (wired)"), (0xC099, "G502 X (wired)"),
    (0x0A5C, "G633 Gaming Headset"), (0x0A89, "G635 Gaming Headset"), (0x0AB5, "G733 Gaming Headset"), (0x0AFE, "G733 Gaming Headset"),
    (0x0B1F, "G733 Gaming Headset"), (0x0A87, "G935 Gaming Headset"),
    (0xC080, "G303 Daedalus Apex"), (0xC08C, "G Pro HERO"), (0xC081, "G900 (wired)"), (0xC09D, "G203 LIGHTSYNC"),
];
/// Headsets reached on their FF43 / 0202 HID++ interface.
const HEADSETS: &[u16] = &[0x0A5C, 0x0A89, 0x0AB5, 0x0AFE, 0x0B1F, 0x0A87];
const RECEIVERS: &[u16] = &[0xC539, 0xC53A, 0xC53F, 0xC541, 0xC545, 0xC547, 0xC54D, 0xC52B, 0xC532, 0xC548];

const FX_OFF: i32 = 0x0000;
const FX_ON: i32 = 0x0001;
const FX_SPECTRUM: i32 = 0x0003;
const FX_BREATHING: i32 = 0x000A;

#[derive(Clone)]
struct Lz { zone: u8, loc: u16, fx: Vec<(u8, i32)> }

/// Battery features, as documented by Solaar: 0x1004 Unified Battery and the older 0x1000 Battery Status.
#[derive(Clone, Copy)]
enum Bat { None, Unified(u8), Status(u8) }

struct Logi { dev: Arc<Mutex<HidDevice>>, idx: u8, rgb: u8, v2: bool, lz: Vec<Lz>, info: Info, direct: bool, last: Vec<Option<Rgb>>, bat: Bat }

fn req(dev: &HidDevice, idx: u8, feature: u8, cmd: u8, data: &[u8], timeout: u64) -> Option<Vec<u8>> {
    let mut b = [0u8; 20];
    b[0] = 0x11; b[1] = idx; b[2] = feature; b[3] = cmd;
    for (i, v) in data.iter().enumerate().take(16) { b[4 + i] = *v; }
    for _ in 0..8 { if hid_read(dev, 0).is_empty() { break; } }
    let _ = dev.write(&b);
    if timeout == 0 { return None; }
    let end = Instant::now() + Duration::from_millis(timeout);
    while Instant::now() < end {
        let r = hid_read(dev, end.saturating_duration_since(Instant::now()).as_millis().max(1) as i32);
        if r.len() < 4 { return None; }
        if r[1] != idx { continue; }
        if r[0] == 0x11 && r[2] == feature && (r[3] & 0xF0) == (cmd & 0xF0) { return Some(r[4..].to_vec()); }
        if (r[0] == 0x10 || r[0] == 0x11) && (r[2] == 0xFF || r[2] == 0x8F) && r[3] == feature { return None; }
    }
    None
}

impl Logi {
    fn rq(&self, feature: u8, cmd: u8, data: &[u8], timeout: u64) -> Option<Vec<u8>> { let d = self.dev.lock().unwrap(); req(&d, self.idx, feature, cmd, data, timeout) }
    fn feature(&self, id: u16) -> u8 { self.rq(0, 0x01, &[(id >> 8) as u8, id as u8], 300).map(|r| r[0]).unwrap_or(0) }

    fn read_name(&self) -> String {
        let f = self.feature(0x0005);
        if f == 0 { return String::new(); }
        let len = self.rq(f, 0x00, &[], 300).map(|r| r[0] as usize).unwrap_or(0);
        let mut s = String::new();
        while s.len() < len {
            let Some(r) = self.rq(f, 0x10, &[s.len() as u8], 300) else { break };
            let part: String = r.iter().take_while(|b| **b != 0).map(|b| *b as char).collect();
            if part.is_empty() { break; }
            s.push_str(&part);
        }
        s.chars().take(len).collect::<String>().trim().to_string()
    }

    fn zones_8070(&self) -> Vec<Lz> {
        let nz = self.rq(self.rgb, 0x00, &[], 300).map(|r| r[0]).unwrap_or(0);
        let mut out = vec![];
        for z in 0..nz {
            let Some(zi) = self.rq(self.rgb, 0x10, &[z], 300) else { continue };
            let mut fx = vec![];
            for i in 0..zi[3] { if let Some(e) = self.rq(self.rgb, 0x20, &[z, i], 300) { fx.push((i, ((e[2] as i32) << 8) | e[3] as i32)); } }
            out.push(Lz { zone: zi[0], loc: ((zi[1] as u16) << 8) | zi[2] as u16, fx });
        }
        out
    }

    fn clusters_8071(&self) -> Vec<Lz> {
        let n = self.rq(self.rgb, 0x00, &[0xFF, 0xFF, 0, 0, 0], 300).map(|r| ((r[1] as usize) << 8) | r[2] as usize).unwrap_or(0);
        let mut out = vec![];
        for i in 0..n.min(64) as u8 {
            let Some(c) = self.rq(self.rgb, 0x00, &[i, 0xFF, 0], 300) else { continue };
            let mut fx = vec![];
            for f in 0..c[4] { if let Some(e) = self.rq(self.rgb, 0x00, &[i, f, 0], 300) { fx.push((f, ((e[2] as i32) << 8) | e[3] as i32)); } }
            out.push(Lz { zone: i, loc: ((c[2] as u16) << 8) | c[3] as u16, fx });
        }
        self.rq(self.rgb, 0x50, &[1, 3, 5], 300); // take the lighting over from the onboard firmware, as G HUB does
        out
    }

    fn set_effect(&self, z: &Lz, fx_id: i32, color: Rgb, speed: i32, brightness: i32, wait: u64) {
        let Some(&(fi, _)) = z.fx.iter().find(|f| f.1 == fx_id) else { return };
        let mut d = [0u8; 16];
        d[0] = z.zone; d[1] = fi; d[2] = color[0]; d[3] = color[1]; d[4] = color[2];
        let s = (speed * 100) as u16;
        if fx_id == FX_SPECTRUM { d[7] = (s >> 8) as u8; d[8] = s as u8; d[9] = brightness as u8; }
        if fx_id == FX_BREATHING { d[5] = (s >> 8) as u8; d[6] = s as u8; d[8] = brightness as u8; }
        d[12] = if self.v2 { 0x01 } else { 0x00 }; // volatile: don't write to onboard memory
        self.rq(self.rgb, if self.v2 { 0x10 } else { 0x30 }, &d, wait);
    }

    fn open(dev: Arc<Mutex<HidDevice>>, d: &hidapi::DeviceInfo, idx: u8) -> Result<Logi, String> {
        let mut l = Logi { dev, idx, rgb: 0, v2: false, lz: vec![], info: Info::default(), direct: false, last: vec![], bat: Bat::None };
        let f70 = l.feature(0x8070);
        let f71 = if f70 != 0 { 0 } else { l.feature(0x8071) };
        if f70 == 0 && f71 == 0 { return Err("no RGB lighting feature".into()); }
        l.rgb = if f70 != 0 { f70 } else { f71 };
        l.v2 = f71 != 0;
        let known = NAMES.iter().find(|n| n.0 == d.product_id()).map(|n| n.1);
        let mut name = match known { Some(n) if idx == 0xFF => n.to_string(), _ => { let n = l.read_name(); if n.is_empty() { d.product_string().unwrap_or("Logitech device").to_string() } else { n } } };
        let up = name.to_uppercase();
        if !(up.starts_with("LOGITECH") || up.starts_with('G') && up.chars().nth(1).map(|c| c.is_ascii_digit()).unwrap_or(false) || up.starts_with("PRO")) { name = format!("Logitech {name}"); }
        let kind = if up.contains("KEYBOARD") || ["G213", "G413", "G512", "G513", "G613", "G713", "G715", "G813", "G815", "G910", "G915"].iter().any(|k| up.contains(k)) { "Keyboard" }
            else if up.contains("HEADSET") || ["G433", "G633", "G635", "G733", "G933", "G935"].iter().any(|k| up.contains(k)) { "Headset" }
            else if up.contains("POWERPLAY") { "Mousemat" } else { "Mouse" };
        l.bat = match l.feature(0x1004) { 0 => match l.feature(0x1000) { 0 => Bat::None, f => Bat::Status(f) }, f => Bat::Unified(f) };
        l.lz = if l.v2 { l.clusters_8071() } else { l.zones_8070() };
        if l.lz.is_empty() { return Err("No lighting zones reported".into()); }
        let zones = if l.lz.len() > 2 { vec![Zone::fixed("Lighting", 1, l.lz.len())] } else {
            l.lz.iter().enumerate().map(|(i, z)| Zone::fixed(&match z.loc { 1 => "Primary Zone".to_string(), 2 => "Logo Zone".to_string(), _ => format!("Zone {}", i + 1) }, 0, 1)).collect()
        };
        let all = vec![
            Mode::direct(-1),
            Mode::new("Off", FX_OFF),
            Mode::one_color("Static", FX_ON, 0, [0, 160, 255]),
            Mode { speed_min: 20, speed_max: 1, speed: 10, brightness_min: 1, brightness_max: 100, brightness: 100, ..Mode::one_color("Breathing", FX_BREATHING, flag::SPEED | flag::BRIGHTNESS, [0, 160, 255]) },
            Mode { flags: flag::SPEED | flag::BRIGHTNESS, speed_min: 20, speed_max: 1, speed: 10, brightness_min: 1, brightness_max: 100, brightness: 100, ..Mode::new("Spectrum Cycle", FX_SPECTRUM) },
        ];
        let modes = all.into_iter().filter(|m| m.value < 0 || l.lz.iter().all(|z| z.fx.iter().any(|f| f.1 == m.value))).collect();
        l.last = vec![None; l.lz.len()];
        l.info = Info {
            name, vendor: "Logitech".into(), kind: kind.into(), description: format!("Logitech HID++ 2.0 (feature {})", if l.v2 { "0x8071" } else { "0x8070" }),
            location: format!("HID: {}{}", path_of(d), if idx != 0xFF { format!(" #{idx}") } else { String::new() }),
            serial: d.serial_number().unwrap_or("").into(), zones, modes, ..Default::default()
        };
        Ok(l)
    }
}

impl Device for Logi {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn battery(&mut self) -> Option<Battery> {
        match self.bat {
            Bat::None => None,
            // get_status: state of charge %, level flags (1 critical, 2 low, 4 good, 8 full), charging (1, 2 charging, 3 full), external power
            Bat::Unified(f) => {
                let r = self.rq(f, 0x10, &[], 250)?;
                let pct = if r[0] > 0 { r[0] } else if r[1] & 8 != 0 { 90 } else if r[1] & 4 != 0 { 50 } else if r[1] & 2 != 0 { 20 } else if r[1] & 1 != 0 { 5 } else { return None };
                Some(Battery { percent: pct.min(100), charging: matches!(r[2], 1..=3) })
            }
            // get_battery_level_status: discharge level %, next level, status (1 recharging, 2 almost full, 3 full, 4 slow recharge)
            Bat::Status(f) => {
                let r = self.rq(f, 0x00, &[], 250)?;
                if r[0] == 0 { return None; }
                Some(Battery { percent: r[0].min(100), charging: matches!(r[2], 1..=4) })
            }
        }
    }
    fn set_direct(&mut self) {
        if self.v2 { self.rq(self.rgb, 0x50, &[1, 3, 5], 300); } else { self.rq(self.rgb, 0x80, &[1, 1], 300); }
        self.direct = true; self.last = vec![None; self.lz.len()];
    }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if !self.direct { self.set_direct(); }
        for (i, z) in self.lz.clone().iter().enumerate() {
            let c = colors.get(i).copied().unwrap_or([0, 0, 0]);
            if self.last[i] == Some(c) { continue; }
            self.set_effect(z, FX_ON, c, 10, 100, 0);
            self.last[i] = Some(c);
        }
    }
    fn set_hardware_mode(&mut self, m: &Mode, opts: &HwOpts) {
        if !self.v2 { self.rq(self.rgb, 0x80, &[0, 0], 300); } // hand control back to the onboard profile engine
        self.direct = false;
        let color = opts.colors.as_ref().and_then(|c| c.first().copied()).or(m.colors.first().copied()).unwrap_or([0, 0, 0]);
        for z in self.lz.clone().iter() { self.set_effect(z, m.value, color, opts.speed.unwrap_or(m.speed), opts.brightness.unwrap_or(m.brightness), 100); }
        let _ = color_mode::NONE;
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        let headset = HEADSETS.contains(&d.product_id()) && d.interface_number() == 3 && d.usage_page() == 0xFF43 && d.usage() == 0x0202;
        if d.vendor_id() != VID || !(headset || (d.usage_page() == 0xFF00 && d.usage() == 2)) || !seen.insert(path_of(d)) { continue; }
        // these have their own driver in logitech_keyboards.rs
        if matches!(d.product_id(), 0xC336 | 0xC33F | 0xC232 | 0xC092 | 0xC09D | 0xC24A) { continue; }
        let known = NAMES.iter().find(|n| n.0 == d.product_id()).map(|n| n.1);
        let dev = match ctx.hid.open_path(d.path()) { Ok(h) => Arc::new(Mutex::new(h)), Err(e) => { if let Some(n) = known { out.push(Detected::Err(format!("{n}: {e}"))); } continue; } };
        let receiver = RECEIVERS.contains(&d.product_id());
        let indexes: Vec<u8> = if receiver { (1..=6).collect() } else { vec![0xFF] };
        let mut found = 0;
        let mut err = String::new();
        for idx in indexes {
            for _ in 0..(if receiver { 1 } else { 3 }) {
                match Logi::open(dev.clone(), d, idx) {
                    Ok(l) => { out.push(Detected::Ok(Box::new(l))); found += 1; break; }
                    Err(e) => { let stop = e.contains("no RGB"); err = e; if stop { break; } sleep_ms(250); }
                }
            }
        }
        if found == 0 && !err.contains("no RGB") && !err.is_empty() { if let Some(n) = known { out.push(Detected::Err(format!("{n}: {err}"))); } }
    }
    out
}
