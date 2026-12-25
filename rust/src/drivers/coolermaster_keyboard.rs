//! Cooler Master MasterKeys / SK / CK / MK keyboards over USB HID. Protocols as documented by OpenRGB's
//! CMKeyboardV1/V2/V3Controller (untested here). Keys are driven as columns (layout tables in
//! coolermaster_keyboard_tables.rs, built from OpenRGB's key maps).
//!   V1 (MasterKeys Pro S / L): 41 02, then 8 × C0 02 <2·n> 00 <16 × RGB>; every report is answered
//!   V2 (SK6xx, CK5xx, MK730, MK750): 41 05, a model-specific start sequence, 56 83 00 00 01 00 00 00 80 01 00 C1 …
//!      FF FF FF FF 00 00 00 00 <40 colour bytes>, 9 × 56 83 <n> 00 <60 colour bytes>, then 51 28 00 00 FF
//!   V3 (CK351, CK721, MK721; wired or 2.4 GHz dongle): custom effect selected in the active profile's registers,
//!      then command 0A with <00 00 len> and R G B FF per LED, split into 62-byte (wired) or 20-byte (dongle) payloads.

use super::coolermaster_keyboard_tables as t;
use super::{hid_drain, hid_match, hid_read, hid_write, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const VID: u16 = 0x2516;

#[derive(Clone, Copy, PartialEq)]
enum Proto { V1, V2, V3 }

/// pid, name, protocol, key table
const MODELS: &[(u16, &str, Proto, &[(u8, u8)])] = &[
    (0x003C, "Cooler Master MasterKeys Pro S", Proto::V1, t::MK_PRO_S_LAYOUT),
    (0x003B, "Cooler Master MasterKeys Pro L", Proto::V1, t::MK_PRO_L_LAYOUT),
    (0x0047, "Cooler Master MasterKeys Pro L White", Proto::V1, t::MK_PRO_S_LAYOUT),
    (0x014B, "Cooler Master SK622 White", Proto::V2, t::SK622_LAYOUT),
    (0x0149, "Cooler Master SK622 Black", Proto::V2, t::SK622_LAYOUT),
    (0x0089, "Cooler Master SK630", Proto::V2, t::SK630_LAYOUT),
    (0x008D, "Cooler Master SK650", Proto::V2, t::SK650_LAYOUT),
    (0x015D, "Cooler Master SK652", Proto::V2, t::SK652_LAYOUT),
    (0x01AB, "Cooler Master SK653", Proto::V2, t::SK652_LAYOUT),
    (0x009F, "Cooler Master CK530", Proto::V2, t::CK530_LAYOUT),
    (0x0147, "Cooler Master CK530 V2", Proto::V2, t::CK530_V2_LAYOUT),
    (0x0145, "Cooler Master CK550 V2", Proto::V2, t::CK550V2_LAYOUT),
    (0x007F, "Cooler Master CK550 V1 / CK552", Proto::V2, t::CK552_LAYOUT),
    (0x008F, "Cooler Master MK730", Proto::V2, t::MK730_LAYOUT),
    (0x0067, "Cooler Master MK750", Proto::V2, t::MK750_LAYOUT),
    (0x014F, "Cooler Master CK351", Proto::V3, t::CK351_LAYOUT),
    (0x016D, "Cooler Master CK721", Proto::V3, t::CK721_LAYOUT),
    (0x0183, "Cooler Master CK721", Proto::V3, t::CK721_LAYOUT),
    (0x01EE, "Cooler Master CK721 LINE", Proto::V3, t::CK721_LAYOUT),
    (0x01F2, "Cooler Master CK721 LINE", Proto::V3, t::CK721_LAYOUT),
    (0x016F, "Cooler Master MK721", Proto::V3, t::CK721_LAYOUT),
    (0x01C3, "Cooler Master MK721", Proto::V3, t::CK721_LAYOUT),
];
const DONGLES: [u16; 3] = [0x0183, 0x01F2, 0x01C3];
const CK351: u16 = 0x014F;

struct Kb { dev: HidDevice, info: Info, pid: u16, proto: Proto, keys: Vec<(usize, u8)>, cols: usize, direct: bool, last: Option<Vec<Rgb>> }

/// The keyboard's column for each key (columns renumbered from 0) and the number of columns.
fn columns(table: &[(u8, u8)]) -> (Vec<(usize, u8)>, usize) {
    let mut cols: Vec<u8> = table.iter().map(|k| k.0).collect();
    cols.sort_unstable();
    cols.dedup();
    (table.iter().map(|k| (cols.binary_search(&k.0).unwrap_or(0), k.1)).collect(), cols.len())
}

/// V3 command reports: 00 <cmd> <80|count on the first, else index> <payload…>.
fn v3_packets(cmd: u8, data: &[u8], dongle: bool) -> Vec<Vec<u8>> {
    let (size, payload) = if dongle { (33, 20) } else { (65, 62) };
    let n = data.len().div_ceil(payload);
    (0..n).map(|i| {
        let mut p = vec![0u8; size];
        p[1] = cmd;
        p[2] = if i == 0 { 0x80 | n as u8 } else { i as u8 };
        let chunk = &data[i * payload..((i + 1) * payload).min(data.len())];
        p[3..3 + chunk.len()].copy_from_slice(chunk);
        p
    }).collect()
}

impl Kb {
    fn dongle(&self) -> bool { DONGLES.contains(&self.pid) }
    /// V1/V2 command: one 65-byte report, then the keyboard's answer.
    fn cmd(&self, bytes: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8];
        b.extend_from_slice(bytes);
        hid_write(&self.dev, &b, 65);
        hid_read(&self.dev, 250)
    }
    fn v3_send(&self, cmd: u8, data: &[u8]) {
        let dongle = self.dongle();
        for p in v3_packets(cmd, data, dongle) {
            if self.dev.write(&p).is_err() { return; }
            sleep_ms(if dongle { 20 } else { 3 });
        }
    }
    fn v3_write_reg(&self, addr: u16, data: &[u8]) {
        let mut b = vec![(addr & 0xFF) as u8, (addr >> 8) as u8, data.len() as u8, 0];
        b.extend_from_slice(data);
        self.v3_send(0x01, &b);
    }
    /// (profile size, profile register, effect-mode register, effect size, LED count, custom effect id)
    fn v3_regs(&self) -> (u16, u16, u16, u16, usize, u8) {
        if self.pid == CK351 { (0x91, 0x244, 0x90, 9, 105, 0x06) } else { (0xC9, 0x324, 0xC8, 10, 71, 0x04) }
    }
    fn v2_start(&self) {
        let magic = |p: u8| { self.cmd(&[0x56, 0x81, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, p, 0x00, 0x00, 0x00, 0xBB, 0xBB, 0xBB, 0xBB]); };
        let startup = || {
            for c in [&[0x12][..], &[0x12, 0x20], &[0x12, 0x01], &[0x12, 0x22], &[0x42, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x01], &[0x43, 0x00, 0x00, 0x00, 0x01]] { self.cmd(c); }
        };
        let profile = |p: u8| { self.cmd(&[0x51, 0x00, 0x00, 0x00, p]); };
        match self.pid {
            0x014B | 0x0149 => { startup(); magic(0x09); }
            0x0089 | 0x008D => profile(0x0C),
            0x015D | 0x01AB => { startup(); magic(0x0C); }
            0x009F | 0x0147 | 0x008F => { profile(0x05); magic(0x0A); }
            0x0145 => { profile(0x05); magic(0x09); }
            0x007F => { self.cmd(&[0x41, 0x80]); magic(0x01); }
            _ => { self.cmd(&[0x56, 0x81, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x00, 0x00, 0xBB, 0xBB, 0xBB]); }
        }
    }
    fn enter_direct(&mut self) {
        hid_drain(&self.dev, 16);
        match self.proto {
            Proto::V1 => {}
            Proto::V2 => {
                self.cmd(&[0x41, 0x80]);
                self.cmd(&[0x52]);
                self.cmd(&[0x56, 0x81, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x88, 0x88, 0x88, 0x88]);
                self.cmd(&[0x41, 0x80]);
                self.cmd(&[0x51, 0x28, 0x00, 0x00, 0xFF]);
            }
            Proto::V3 => {
                let (psize, preg, mreg, esize, _, effect) = self.v3_regs();
                self.v3_send(0x02, &[(preg & 0xFF) as u8, (preg >> 8) as u8, 0x01, 0x00]);
                let r = hid_read(&self.dev, 200);
                let profile = if r.len() > 6 && r[0] == 0x02 && r[6] < 4 { r[6] as u16 } else { 0 };
                self.v3_write_reg(profile * psize + mreg, &[effect]);
                // brightness FF FF, speed 3 of 1..5 with direction "left", no colours
                let mut e = vec![0xFF, 0xFF, 0x12, 0, 0, 0, 0, 0, 0];
                if esize >= 10 { e.push(0x06); }
                self.v3_write_reg(profile * psize + effect as u16 * esize, &e);
            }
        }
        self.direct = true;
    }
}

impl Device for Kb {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.direct = false; self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        let c: Vec<Rgb> = (0..self.cols).map(|i| colors.get(i).copied().unwrap_or([0, 0, 0])).collect();
        if self.last.as_ref() == Some(&c) { return; }
        if !self.direct { self.enter_direct(); }
        let mut map = [[0u8; 3]; 256];
        for &(col, led) in &self.keys { map[led as usize] = c[col]; }
        match self.proto {
            Proto::V1 => {
                self.cmd(&[0x41, 0x02]);
                for i in 0..8 {
                    let mut p = vec![0xC0, 0x02, (i * 2) as u8, 0x00];
                    for x in &map[i * 16..i * 16 + 16] { p.extend_from_slice(x); }
                    self.cmd(&p);
                }
            }
            Proto::V2 => {
                self.cmd(&[0x41, 0x05]);
                self.v2_start();
                let lin: Vec<u8> = map.iter().flat_map(|x| *x).collect();
                let mut p = vec![0x56, 0x83, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x80, 0x01, 0x00, 0xC1, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00];
                p.extend_from_slice(&lin[..40]);
                self.cmd(&p);
                for i in 1..10usize {
                    let mut p = vec![0x56, 0x83, i as u8, 0x00];
                    p.extend_from_slice(&lin[40 + (i - 1) * 60..40 + i * 60]);
                    self.cmd(&p);
                }
                self.cmd(&[0x51, 0x28, 0x00, 0x00, 0xFF]);
            }
            Proto::V3 => {
                let n = self.v3_regs().4;
                let len = (n * 4) as u16;
                let mut d = vec![0x00, 0x00, (len & 0xFF) as u8, (len >> 8) as u8];
                for x in &map[..n] { d.extend_from_slice(&[x[0], x[1], x[2], 0xFF]); }
                self.v3_send(0x0A, &d);
            }
        }
        self.last = Some(c);
    }
    /// V1 / V2: hand the lighting back to the keyboard's own effects.
    fn close(&mut self) { if self.proto != Proto::V3 && self.direct { self.cmd(&[0x41, 0x00]); } }
}

fn firmware(kb: &Kb) -> String {
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim_end_matches('\0').trim().to_string();
    match kb.proto {
        Proto::V1 => { kb.cmd(&[0x41, 0x00]); let r = kb.cmd(&[0x01, 0x02]); r.get(4..).map(|b| text(&b[..b.iter().position(|x| *x == 0).unwrap_or(b.len())])).unwrap_or_default() }
        Proto::V2 => {
            kb.cmd(&[0x41, 0x00]);
            let r = kb.cmd(&[0x12, 0x20]);
            let u: Vec<u16> = r.get(8..).unwrap_or(&[]).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            String::from_utf16_lossy(&u)
        }
        Proto::V3 => String::new(),
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = vec![];
    for d in ctx.hid.device_list() {
        let Some(&(pid, name, proto, table)) = MODELS.iter().find(|m| d.vendor_id() == VID && m.0 == d.product_id()) else { continue };
        let ok = match proto {
            Proto::V1 | Proto::V2 => hid_match(d, 1, 0xFF00, 1),
            Proto::V3 if DONGLES.contains(&pid) => hid_match(d, 3, 0xFF0A, 1),
            Proto::V3 => hid_match(d, 3, 0xFF00, 2),
        };
        if !ok || seen.contains(&path_of(d)) { continue; }
        seen.push(path_of(d));
        let dev = match ctx.hid.open_path(d.path()) { Ok(x) => x, Err(e) => { out.push(Detected::Err(format!("{name}: {e}"))); continue; } };
        let (keys, cols) = columns(table);
        let mut kb = Kb {
            dev, pid, proto, keys, cols, direct: false, last: None,
            info: Info {
                name: name.into(), vendor: "Cooler Master".into(), kind: "Keyboard".into(),
                description: format!("Cooler Master keyboard{} (untested)", if DONGLES.contains(&pid) { " over its 2.4 GHz dongle" } else { "" }),
                location: format!("HID: {}", path_of(d)), serial: String::new(), zones: vec![Zone::fixed("Keys (columns)", 1, cols)],
                modes: vec![Mode::direct(-1)],
                min_frame_ms: match proto { Proto::V1 => 60, Proto::V2 => 120, Proto::V3 if DONGLES.contains(&pid) => 320, Proto::V3 => 40 }, ..Default::default()
            },
        };
        hid_drain(&kb.dev, 16);
        kb.info.version = firmware(&kb);
        out.push(Detected::Ok(Box::new(kb)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_tables_fit_the_protocols() {
        for &(_, name, proto, table) in MODELS {
            let max = table.iter().map(|k| k.1 as usize).max().unwrap_or(0);
            let limit = match proto { Proto::V1 => 128, Proto::V2 => 193, Proto::V3 => if table.len() > 70 { 105 } else { 71 } };
            assert!(max < limit, "{name}: LED {max} beyond {limit}");
            let (_, cols) = columns(table);
            assert!((10..=24).contains(&cols), "{name}: {cols} columns");
        }
    }
    #[test]
    fn v3_packet_split() {
        let data: Vec<u8> = (0..288u16).map(|i| i as u8).collect();
        let wired = v3_packets(0x0A, &data, false);
        assert_eq!(wired.len(), 5);
        assert_eq!(&wired[0][..4], &[0, 0x0A, 0x85, 0]);
        assert_eq!(wired[1][2], 1);
        assert_eq!(wired[1][3], 62);
        let dongle = v3_packets(0x0A, &data, true);
        assert_eq!((dongle.len(), dongle[0].len()), (15, 33));
    }
}
