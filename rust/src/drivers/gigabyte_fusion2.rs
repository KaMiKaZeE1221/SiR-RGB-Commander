//! Gigabyte RGB Fusion 2 USB (ITE IT8297 / IT5702 / IT5711 / IT8950 on Gigabyte and AORUS motherboards, and the
//! GC-USB adapter). Protocol as documented by OpenRGB's GigabyteRGBFusion2USBController. Everything is a
//! 64-byte feature report with report id 0xCC:
//!   info CC 60 → get report (LED size classes at 8..10, product name at 12..39, strip byte order at 44..51)
//!   board LEDs: effect packet CC <0x20> <zone mask u32> … <type 1 = static> <brightness> <colour B G R>, apply CC 28 FF 00
//!   addressable headers: disable built-in effect CC 32 <mask> 00, LED size CC 34 …, then stream
//!   CC <58|59> <byte offset u16> <bytes> <up to 19 LEDs>
//! Only volatile commands are used: nothing is saved to the controller's flash.

use super::{path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const MODELS: &[(u16, u16)] = &[(0x048D, 0x8297), (0x048D, 0x8950), (0x048D, 0x5702), (0x048D, 0x5711), (0x0414, 0xA100)];
const STREAMS: [u8; 2] = [0x58, 0x59];

struct Fusion {
    dev: HidDevice, info: Info, pid: u16,
    /// byte positions of R, G, B within each LED for the two addressable headers
    order: [[usize; 3]; 2],
    last: Option<Vec<Rgb>>, board: Option<Rgb>, prepared: bool,
}

fn class_of(n: usize) -> u8 { if n <= 32 { 0 } else if n <= 64 { 1 } else if n <= 256 { 2 } else if n <= 512 { 3 } else { 4 } }
fn leds_of(class: u8) -> usize { match class { 0 => 32, 1 => 64, 2 => 256, 3 => 512, _ => 1024 } }

impl Fusion {
    fn feature(&self, bytes: &[u8]) {
        let mut b = [0u8; 64];
        b[0] = 0xCC;
        b[1..1 + bytes.len()].copy_from_slice(bytes);
        let _ = self.dev.send_feature_report(&b);
    }
    fn apply_all(&self) { self.feature(&[0x28, 0xFF, if self.pid == 0x5711 { 0x07 } else { 0x00 }]); }
    fn prepare(&mut self) {
        let z = &self.info.zones;
        let (a, b) = (z.get(1).map(|z| z.leds).unwrap_or(0), z.get(2).map(|z| z.leds).unwrap_or(0));
        self.feature(&[0x34, (class_of(b) << 4) | class_of(a), 0, 0]);
        self.feature(&[0x32, 0x03, 0x00]); // built-in effect off on both addressable headers
        self.prepared = true;
    }
    fn set_board(&mut self, c: Rgb) {
        if self.board == Some(c) { return; }
        self.board = Some(c);
        // every non-addressable LED register (0x20.. with the D_LED bits 5 and 6 left out)
        let mut p = [0u8; 34];
        p[0] = 0x20;
        p[1] = 0x9F;
        p[10] = 0x01; // static
        p[11] = 0xFF; p[12] = 0x00;
        p[13] = c[2]; p[14] = c[1]; p[15] = c[0];
        self.feature(&p);
        self.apply_all();
    }
    fn stream(&self, hdr: usize, leds: &[Rgb]) {
        let o = self.order[hdr];
        let mut start = 0;
        while start < leds.len() {
            let n = (leds.len() - start).min(19);
            let off = start * 3;
            let mut p = vec![STREAMS[hdr], (off & 0xFF) as u8, (off >> 8) as u8, (n * 3) as u8];
            let mut px = vec![0u8; n * 3];
            for (i, c) in leds[start..start + n].iter().enumerate() { px[i * 3 + o[0]] = c[0]; px[i * 3 + o[1]] = c[1]; px[i * 3 + o[2]] = c[2]; }
            p.extend_from_slice(&px);
            self.feature(&p);
            start += n;
        }
    }
}

impl Device for Fusion {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; self.board = None; self.prepared = false; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.last = Some(colors.to_vec());
        if !self.prepared { self.prepare(); }
        self.set_board(colors.first().copied().unwrap_or([0, 0, 0]));
        let mut k = 1;
        let mut streamed = false;
        for h in 0..2 {
            let n = self.info.zones.get(h + 1).map(|z| z.leds).unwrap_or(0);
            if n == 0 { continue; }
            let leds: Vec<Rgb> = (0..n).map(|i| colors.get(k + i).copied().unwrap_or([0, 0, 0])).collect();
            k += n;
            self.stream(h, &leds);
            streamed = true;
        }
        if streamed { self.feature(&[0x28, 0, 0, 0, 0]); }
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(z) = self.info.zones.get_mut(zone) else { return false };
        if z.min == z.max { return false; }
        z.leds = count.clamp(z.min, z.max);
        self.last = None; self.prepared = false;
        true
    }
    fn close(&mut self) { self.feature(&[0x32, 0x00, 0x00]); self.apply_all(); } // built-in effects back on
}

/// Strip byte order from the calibration word: byte0 = blue index, byte1 = green, byte2 = red. 0 means unset → GRB.
fn order_of(v: u32) -> [usize; 3] {
    let (b, g, r) = ((v & 0xFF) as usize, ((v >> 8) & 0xFF) as usize, ((v >> 16) & 0xFF) as usize);
    let mut seen = [r, g, b]; seen.sort();
    if seen == [0, 1, 2] { [r, g, b] } else { [1, 0, 2] }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for d in ctx.hid.device_list() {
        let Some(&(_, pid)) = MODELS.iter().find(|m| m.0 == d.vendor_id() && m.1 == d.product_id()) else { continue };
        if d.usage_page() != 0xFF89 { continue; }
        let r = (|| -> Result<Fusion, String> {
            let dev = ctx.hid.open_path(d.path()).map_err(|e| e.to_string())?;
            let mut f = Fusion { dev, info: Info::default(), pid, order: [[1, 0, 2]; 2], last: None, board: None, prepared: false };
            f.feature(&[0x60, 0x00]);
            let mut rep = [0u8; 64];
            rep[0] = 0xCC;
            let n = f.dev.get_feature_report(&mut rep).map_err(|e| format!("no reply: {e}"))?;
            if n < 52 { return Err("short reply".into()); }
            let product = String::from_utf8_lossy(&rep[12..40]).trim_matches(char::from(0)).trim().to_string();
            let le = |i: usize| u32::from_le_bytes([rep[i], rep[i + 1], rep[i + 2], rep[i + 3]]);
            f.order = [order_of(le(44)), order_of(le(48))];
            let max = [leds_of(rep[8] & 0x0F), leds_of((rep[8] >> 4) & 0x0F)];
            let cap = if pid == 0x5702 || pid == 0x5711 { 256 } else { 1024 };
            let zones = vec![
                Zone::fixed("Board LEDs", 0, 1),
                Zone::sized("Addressable Header 1 (D_LED1)", 0, 0, max[0].min(cap)),
                Zone::sized("Addressable Header 2 (D_LED2)", 0, 0, max[1].min(cap)),
            ];
            let board = super::reg_query("HKLM\\HARDWARE\\DESCRIPTION\\System\\BIOS", "BaseBoardProduct");
            f.info = Info {
                name: board.map(|b| format!("Gigabyte {b}")).unwrap_or_else(|| if product.is_empty() { "Gigabyte RGB Fusion 2".into() } else { product.clone() }),
                vendor: "Gigabyte".into(), kind: "Motherboard".into(), description: format!("Gigabyte RGB Fusion 2 USB ({product})"),
                location: format!("HID: {}", path_of(d)), serial: String::new(), version: format!("{:X}", le(4)), zones, modes: vec![Mode::direct(-1)],
                min_frame_ms: 33, ..Default::default()
            };
            Ok(f)
        })();
        out.push(match r { Ok(f) => Detected::Ok(Box::new(f)), Err(e) => Detected::Err(format!("Gigabyte RGB Fusion 2: {e}")) });
    }
    out
}
