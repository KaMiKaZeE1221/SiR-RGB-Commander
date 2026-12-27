//! ASUS Aura USB motherboard / addressable controllers (0B05:1939, 19AF, 1AA6 ...).
//! Protocol: 65-byte HID output reports starting with report id 0xEC.

use super::{hid_drain, hid_read, hid_write, path_of, Ctx};
use crate::device::{color_mode, sleep_ms, Detected, Device, HwOpts, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

const VID: u16 = 0x0B05;
pub(crate) const PIDS: &[u16] = &[0x1867, 0x1872, 0x18A3, 0x18A5, 0x18F3, 0x1939, 0x19AF, 0x1AA6, 0x1BED, 0x1B29];
const LEDS_PER_PACKET: usize = 20;
pub const ARGB_DEFAULT: usize = 30;

const MODES: &[(&str, i32, bool)] = &[
    ("Off", 0, false), ("Static", 1, true), ("Breathing", 2, true), ("Flashing", 3, true), ("Spectrum Cycle", 4, false),
    ("Rainbow", 5, false), ("Spectrum Cycle Breathing", 6, false), ("Chase Fade", 7, true), ("Spectrum Cycle Chase Fade", 8, false),
    ("Chase", 9, true), ("Spectrum Cycle Chase", 10, false), ("Spectrum Cycle Wave", 11, false), ("Chase Rainbow Pulse", 12, false),
    ("Random Flicker", 13, false), ("Gentle Transition", 16, false), ("Wave Propagation", 17, false), ("Wave Propagation Pause", 18, false), ("Red Pulse", 19, false),
];

#[derive(Clone)]
struct Channel { effect: u8, direct: u8, leds: usize, headers: usize, fixed: bool }

struct Aura {
    dev: HidDevice,
    info: Info,
    channels: Vec<Channel>,
    effect_channels: Vec<u8>,
    zone_ch: Vec<(usize, usize)>, // per zone: (channel index, offset in channel)
    direct: bool,
}

impl Aura {
    fn write(&self, bytes: &[u8]) { let mut b = vec![0xEC]; b.extend_from_slice(bytes); hid_write(&self.dev, &b, 65); }
    fn drain(&self) { for _ in 0..64 { if hid_read(&self.dev, 10).is_empty() { break; } } }
    fn request(&self, bytes: &[u8], expect: u8, timeout: u64) -> Option<Vec<u8>> {
        self.drain();
        self.write(bytes);
        let end = Instant::now() + Duration::from_millis(timeout);
        while Instant::now() < end {
            let left = end.saturating_duration_since(Instant::now()).as_millis().max(1) as i32;
            let r = hid_read(&self.dev, left);
            if r.is_empty() { break; }
            if r.get(1) == Some(&expect) { return Some(r); }
        }
        None
    }

    fn open(dev: HidDevice, path: String, serial: String, board: &str) -> Result<Aura, String> {
        let mut a = Aura { dev, info: Info::default(), channels: vec![], effect_channels: vec![], zone_ch: vec![], direct: false };
        let mut version = String::new();
        if let Some(fw) = a.request(&[0x82], 0x02, 500) {
            version = String::from_utf8_lossy(&fw[2..18.min(fw.len())]).split('\0').next().unwrap_or("").to_string();
        }
        let cfg = a.request(&[0xB0], 0x30, 500).ok_or("Aura controller did not return its config table")?;
        let t = &cfg[4..cfg.len().min(64)];
        let total_mb = *t.get(0x1B).unwrap_or(&0) as usize;
        let mut rgb_headers = *t.get(0x1D).unwrap_or(&0) as usize;
        let argb_headers = *t.get(0x02).unwrap_or(&0) as usize;
        if total_mb < rgb_headers { rgb_headers = 0; }

        // Which effect channel drives what (newer firmware); otherwise the classic layout.
        let mut chans: Vec<(u8, u8)> = vec![];
        for ch in 0..16u8 {
            a.drain();
            a.write(&[0x31, ch]);
            match a.request(&[0xB1], 0x31, 300) {
                Some(r) if r.get(2) == Some(&ch) && r.get(3).copied().unwrap_or(0) != 0 => chans.push((ch, r[3])),
                _ => break,
            }
        }
        let fixed: Vec<u8> = chans.iter().filter(|c| c.1 & 0xF0 == 0x10).map(|c| c.0).collect();
        let mut argb_map: Vec<i32> = vec![-1; argb_headers];
        for c in chans.iter().filter(|c| c.1 & 0xF0 == 0x20) { let i = (c.1 & 0x0F) as usize; if i < argb_headers { argb_map[i] = c.0 as i32; } }
        let use_info = !chans.is_empty() && (total_mb == 0 || !fixed.is_empty()) && argb_map.iter().all(|x| *x >= 0);
        let from_zero = version.starts_with("AULA3-AR32");

        let mut effect_ch = 0u8;
        if total_mb > 0 {
            let eff = if use_info { fixed[0] } else if from_zero { argb_headers as u8 } else { let e = effect_ch; effect_ch += 1; e };
            a.channels.push(Channel { effect: eff, direct: 0x04, leds: total_mb, headers: rgb_headers, fixed: true });
        }
        for i in 0..argb_headers {
            let eff = if use_info { argb_map[i] as u8 } else { effect_ch };
            effect_ch += 1;
            a.channels.push(Channel { effect: eff, direct: i as u8, leds: 1, headers: 0, fixed: false });
        }
        a.effect_channels = if use_info { chans.iter().map(|c| c.0).collect() } else { a.channels.iter().map(|c| c.effect).collect() };

        let mut zones = vec![];
        for (ci, c) in a.channels.iter().enumerate() {
            if c.fixed {
                let onboard = c.leds - c.headers;
                if onboard > 0 { zones.push(Zone::fixed("Aura Mainboard", 1, onboard)); a.zone_ch.push((ci, 0)); }
                for h in 0..c.headers { zones.push(Zone::fixed(&format!("RGB Header {} (12V)", h + 1), 0, 1)); a.zone_ch.push((ci, onboard + h)); }
            } else {
                zones.push(Zone::sized(&format!("Addressable RGB Header {}", c.direct + 1), ARGB_DEFAULT, 0, 240));
                a.zone_ch.push((ci, 0));
            }
        }
        let mut modes = vec![Mode::direct(0xFF)];
        for (n, v, col) in MODES { modes.push(if *col { Mode::one_color(n, *v, 0, [255, 0, 80]) } else { Mode::new(n, *v) }); }
        a.info = Info {
            name: board.into(), vendor: "ASUS".into(), kind: "Motherboard".into(), description: "ASUS Aura USB controller".into(),
            location: format!("HID: {path}"), serial, version, zones, modes, ..Default::default()
        };
        // Switch to the "gen1" protocol.
        a.write(&[0x52, 0x53, 0x00, 0x01]);
        hid_read(&a.dev, 100);
        sleep_ms(50);
        Ok(a)
    }

    fn send_effect(&self, ch: u8, m: u8) { self.write(&[0x35, ch, 0x00, 0x00, m]); }

    fn send_direct(&self, device: u8, colors: &[Rgb]) {
        let n = colors.len();
        let (mut done, mut offset, mut cmd) = (0usize, 0usize, device);
        while done < n {
            let mut in_pkt = LEDS_PER_PACKET;
            if done + in_pkt >= n { in_pkt = n - done; cmd |= 0x80; }
            let mut b = vec![0x40, cmd, (offset & 0xFF) as u8, in_pkt as u8];
            for c in &colors[done..done + in_pkt] { b.extend_from_slice(c); }
            self.write(&b);
            done += in_pkt; offset += in_pkt;
            if done > 255 { cmd |= 0x10; offset = done - 256; }
        }
    }
}

impl Device for Aura {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { for ch in self.effect_channels.clone() { self.send_effect(ch, 0xFF); } self.direct = true; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if !self.direct { self.set_direct(); }
        // Zones sharing a channel (onboard LEDs + 12V headers) go out as one packet set.
        let mut per: Vec<Vec<Option<Rgb>>> = vec![vec![]; self.channels.len()];
        let mut o = 0;
        for (zi, z) in self.info.zones.iter().enumerate() {
            let (ci, off) = self.zone_ch[zi];
            let arr = &mut per[ci];
            for i in 0..z.leds {
                if arr.len() <= off + i { arr.resize(off + i + 1, None); }
                arr[off + i] = Some(colors.get(o + i).copied().unwrap_or([0, 0, 0]));
            }
            o += z.leds;
        }
        for (ci, arr) in per.iter().enumerate() {
            if !arr.is_empty() { let c: Vec<Rgb> = arr.iter().map(|c| c.unwrap_or([0, 0, 0])).collect(); self.send_direct(self.channels[ci].direct, &c); }
        }
    }
    fn set_hardware_mode(&mut self, m: &Mode, opts: &HwOpts) {
        self.direct = false;
        let color = opts.colors.as_ref().and_then(|c| c.first().copied()).or(m.colors.first().copied()).unwrap_or([255, 0, 80]);
        let mut start = 0usize;
        for c in self.channels.clone() {
            self.send_effect(c.effect, m.value as u8);
            if m.color_mode == color_mode::SPECIFIC {
                let mask: u32 = ((1u32 << c.leds.min(31)) - 1) << start.min(31);
                let mut b = vec![0x36, ((mask >> 8) & 0xFF) as u8, (mask & 0xFF) as u8, 0x00];
                while b.len() < 4 + 3 * start { b.push(0); }
                for _ in 0..c.leds { b.extend_from_slice(&color); }
                b.truncate(64);
                self.write(&b);
            }
            start += c.leds;
        }
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        if d.vendor_id() != VID || !PIDS.contains(&d.product_id()) || d.usage_page() != 0xFF72 || !seen.insert(path_of(d)) { continue; }
        let r = ctx.hid.open_path(d.path()).map_err(|e| e.to_string()).and_then(|dev| {
            hid_drain(&dev, 8);
            Aura::open(dev, path_of(d), d.serial_number().unwrap_or("").to_string(), &ctx.board_name)
        });
        out.push(match r { Ok(a) => Detected::Ok(Box::new(a)), Err(e) => Detected::Err(format!("ASUS Aura USB: {e}")) });
    }
    out
}
