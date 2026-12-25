//! SteelSeries keyboards, mice, mousemats and headsets (USB HID 1038:xxxx), from OpenRGB's SteelSeries controllers.
//!   Apex 5/7/9/Pro: feature report <id> <count> then <HID key> R G B per key (643 bytes, 513 on the Apex 9);
//!     id 3A on older firmware, 40 (61 wireless) on 2023+ boards which first get 4B; 3B / 41 hands back to the board.
//!   Apex 3 (10 zones): 0A 00 <brightness> then 0B 00 RGB…; Apex 3 TKL (8 zones): 21 FF RGB…, brightness 23.
//!   Rival 100/300: 05 / 08 <zone> RGB (9 bytes) after effect 07 <zone> 01; Rival 600: 1C 27 00 <mask> RGB;
//!   Rival 650: four reports per LED; Rival 700/710: feature report 05 00 <zone> RGB … <zone> 01.
//!   Sensei / Rival 310: 5B 00 <zone> … static colour at 1C; Rival 3: 05 00 <zone> RGB <brightness>, effect 06 00 04.
//!   Rival 5: feature 21 FF 03 + 10 × RGB. Aerox 3/5: init 2D, 21 <mask> RGB…, brightness 23.
//!   Aerox wireless: 21 01 <zone> RGB (bit 40 set on the command through the 2.4 GHz dongle).
//!   QCK Prism: feature report 0E with two colours, then 0D.
//!   Apex M750: feature reports 00 00 00 01 00 85 … to take over, then 00 00 01 8E 01 03 06 16 + 6 × 22 key grid RGB.
//!   Apex (OG) / 350: 07 00 then five zones of R G B 08. Siberia 350: 01 00 <cmd> <length> … (95 80 BF, 80 52 20, 83 RGB, 93 03 80).
//!   Arctis 5: 37-byte reports 06 81 43 01 22/23, 06 8A 42 00 20 41 00 RGB FF 32 C8 C8, then select / apply the zone.
//!   Arctis Nova 3: 521-byte 06 AA <zone> … RGB at 2D, then 06 A5 (select) and 06 09 / A3 (apply).
use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

#[derive(Clone, Copy, PartialEq)]
enum P { Apex, Apex3T, Apex3E, ApexM, ApexOld, R100, R300, R600, R650, R700, Sensei, R3, R3W, R5, Aerox3, Aerox5, AeroxW(bool, bool), Qck, Siberia, Arctis5, Nova3 }

// pid, name, protocol, interface, usage page (0 = any)
const MODELS: &[(u16, &str, P, i32, u16)] = &[
    (0x161C, "SteelSeries Apex 5", P::Apex, 1, 0), (0x1612, "SteelSeries Apex 7", P::Apex, 1, 0), (0x1618, "SteelSeries Apex 7 TKL", P::Apex, 1, 0),
    (0x1634, "SteelSeries Apex 9 TKL", P::Apex, 1, 0), (0x1620, "SteelSeries Apex 9 Mini", P::Apex, 1, 0), (0x1610, "SteelSeries Apex Pro", P::Apex, 1, 0),
    (0x1614, "SteelSeries Apex Pro TKL", P::Apex, 1, 0), (0x1628, "SteelSeries Apex Pro TKL 2023", P::Apex, 1, 0),
    (0x1630, "SteelSeries Apex Pro TKL 2023 Wireless", P::Apex, 3, 0xFFC0), (0x1632, "SteelSeries Apex Pro TKL 2023 Wireless", P::Apex, 3, 0xFFC0),
    (0x1642, "SteelSeries Apex Pro TKL Gen 3", P::Apex, 1, 0), (0x1644, "SteelSeries Apex Pro TKL Gen 3 Wireless", P::Apex, 3, 0xFFC0),
    (0x1646, "SteelSeries Apex Pro TKL Gen 3 Wireless", P::Apex, 3, 0xFFC0), (0x1640, "SteelSeries Apex Pro 3", P::Apex, 1, 0),
    (0x161A, "SteelSeries Apex 3", P::Apex3T, 3, 0), (0x1622, "SteelSeries Apex 3 TKL", P::Apex3E, 1, 0xFFC0),
    (0x1702, "SteelSeries Rival 100", P::R100, 0, 0), (0x170C, "SteelSeries Rival 100 DotA 2 Edition", P::R100, 0, 0), (0x1814, "SteelSeries Rival 105", P::R100, 0, 0),
    (0x1816, "SteelSeries Rival 106", P::R100, 0, 0), (0x1729, "SteelSeries Rival 110", P::R100, 0, 0),
    (0x1710, "SteelSeries Rival 300", P::R300, 0, 0), (0x1714, "Acer Predator Gaming Mouse (Rival 300)", P::R300, 0, 0), (0x1394, "SteelSeries Rival 300 CS:GO Fade Edition", P::R300, 0, 0),
    (0x1716, "SteelSeries Rival 300 CS:GO Fade Edition", P::R300, 0, 0), (0x171A, "SteelSeries Rival 300 CS:GO Hyperbeast Edition", P::R300, 0, 0),
    (0x1392, "SteelSeries Rival 300 Dota 2 Edition", P::R300, 0, 0), (0x1718, "SteelSeries Rival 300 HP Omen Edition", P::R300, 0, 0),
    (0x1720, "SteelSeries Rival 310", P::Sensei, 0, 0), (0x171E, "SteelSeries Rival 310 CS:GO Howl Edition", P::Sensei, 0, 0), (0x1736, "SteelSeries Rival 310 PUBG Edition", P::Sensei, 0, 0),
    (0x1832, "SteelSeries Sensei TEN", P::Sensei, 0, 0), (0x1834, "SteelSeries Sensei TEN CS:GO Neon Rider Edition", P::Sensei, 0, 0), (0x1722, "SteelSeries Sensei 310", P::Sensei, 0, 0),
    (0x1724, "SteelSeries Rival 600", P::R600, 0, 0), (0x172E, "SteelSeries Rival 600 Dota 2 Edition", P::R600, 0, 0),
    (0x172B, "SteelSeries Rival 650", P::R650, 0, 0), (0x1726, "SteelSeries Rival 650 Wireless", P::R650, 0, 0),
    (0x1700, "SteelSeries Rival 700", P::R700, 0, 0), (0x1730, "SteelSeries Rival 710", P::R700, 0, 0),
    (0x1824, "SteelSeries Rival 3", P::R3, 3, 0), (0x184C, "SteelSeries Rival 3", P::R3, 3, 0), (0x1830, "SteelSeries Rival 3 Wireless", P::R3W, 3, 0xFFC0),
    (0x183C, "SteelSeries Rival 5", P::R5, 0, 0xFFC0),
    (0x1836, "SteelSeries Aerox 3", P::Aerox3, 3, 0xFFC0), (0x1850, "SteelSeries Aerox 5", P::Aerox5, 3, 0xFFC0),
    (0x1838, "SteelSeries Aerox 3 Wireless", P::AeroxW(true, false), 3, 0xFFC0), (0x183A, "SteelSeries Aerox 3 Wireless (wired)", P::AeroxW(false, false), 3, 0xFFC0),
    (0x1878, "SteelSeries Aerox 3 CS2 Dragon Lore Edition Wireless", P::AeroxW(true, false), 3, 0xFFC0), (0x187A, "SteelSeries Aerox 3 CS2 Dragon Lore Edition (wired)", P::AeroxW(false, false), 3, 0xFFC0),
    (0x1890, "SteelSeries Aerox 3 Wireless Gen 2", P::AeroxW(true, false), 3, 0xFFC0),
    (0x1852, "SteelSeries Aerox 5 Wireless", P::AeroxW(true, false), 3, 0xFFC0), (0x1854, "SteelSeries Aerox 5 Wireless (wired)", P::AeroxW(false, false), 3, 0xFFC0),
    (0x185C, "SteelSeries Aerox 5 Destiny 2 Edition Wireless", P::AeroxW(true, false), 3, 0xFFC0), (0x185E, "SteelSeries Aerox 5 Destiny 2 Edition (wired)", P::AeroxW(false, false), 3, 0xFFC0),
    (0x1860, "SteelSeries Aerox 5 Diablo IV Edition Wireless", P::AeroxW(true, false), 3, 0xFFC0), (0x1862, "SteelSeries Aerox 5 Diablo IV Edition (wired)", P::AeroxW(false, false), 3, 0xFFC0),
    (0x1858, "SteelSeries Aerox 9 Wireless", P::AeroxW(true, true), 3, 0xFFC0), (0x185A, "SteelSeries Aerox 9 Wireless (wired)", P::AeroxW(false, true), 3, 0xFFC0),
    (0x150A, "SteelSeries QCK Prism Cloth Medium", P::Qck, 0, 0), (0x150D, "SteelSeries QCK Prism Cloth XL", P::Qck, 0, 0), (0x151E, "SteelSeries QCK Prism Cloth XL Destiny Ed.", P::Qck, 0, 0),
    (0x1520, "SteelSeries QCK Prism Cloth XL Destiny 2 Lightfall Ed.", P::Qck, 0, 0), (0x1514, "SteelSeries QCK Prism Cloth XL CS:GO Neon Rider Ed.", P::Qck, 0, 0),
    (0x151C, "SteelSeries QCK Prism Cloth XL CS:GO Neo Noir Ed.", P::Qck, 0, 0), (0x1516, "SteelSeries QCK Prism Cloth 3XL", P::Qck, 0, 0),
    (0x1518, "SteelSeries QCK Prism Cloth 4XL", P::Qck, 0, 0), (0x151A, "SteelSeries QCK Prism Cloth 5XL", P::Qck, 0, 0),
    (0x0616, "SteelSeries Apex M750", P::ApexM, 2, 0), (0x1202, "SteelSeries Apex (OG) / Apex Fnatic", P::ApexOld, 0, 0), (0x1206, "SteelSeries Apex 350", P::ApexOld, 0, 0),
    (0x1229, "SteelSeries Siberia 350", P::Siberia, 3, 0), (0x1250, "SteelSeries Arctis 5", P::Arctis5, 5, 0), (0x12AA, "SteelSeries Arctis 5", P::Arctis5, 5, 0),
    (0x12EC, "SteelSeries Arctis Nova 3", P::Nova3, 4, 0xFFC0),
];

/// Apex M750: the board's 6 × 22 key grid, each entry the LED index it shows (FF = no key).
const APEX_M_KEYS: [u8; 132] = [
    79, 82, 81, 255, 40, 255, 255, 255, 255, 85, 86, 87, 83, 255, 255, 75, 76, 74, 255, 104, 255, 105,
    80, 25, 23, 2, 21, 1, 13, 12, 49, 50, 51, 255, 84, 255, 255, 255, 77, 255, 95, 96, 97, 94,
    52, 0, 18, 3, 5, 6, 7, 9, 10, 11, 46, 47, 255, 36, 255, 255, 255, 255, 98, 99, 100, 255,
    39, 16, 22, 4, 17, 19, 24, 20, 8, 14, 15, 43, 44, 255, 88, 71, 72, 73, 101, 102, 103, 93,
    48, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 41, 42, 255, 38, 68, 69, 70, 89, 90, 91, 92,
    37, 53, 54, 55, 56, 255, 57, 58, 59, 60, 255, 61, 62, 63, 64, 65, 66, 67, 255, 255, 255, 255,
];

/// HID usage of each Apex key, in LED order.
const APEX_KEYS: [u8; 112] = [
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17,
    0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B,
    0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40,
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50, 0x51, 0x52, 0x64, 0xE0,
    0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xF0, 0x31, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
    0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x60, 0x61, 0x62, 0x63, 0xFB,
];

struct Ss { dev: HidDevice, info: Info, p: P, pid: u16, gen: u8, reset: u8, last: Option<Vec<Rgb>> }

impl Ss {
    fn w(&self, bytes: &[u8], len: usize) { hid_write(&self.dev, &[&[0u8][..], bytes].concat(), len); }
    fn f(&self, bytes: &[u8], len: usize) { let mut b = vec![0u8; len]; b[1..1 + bytes.len()].copy_from_slice(bytes); let _ = self.dev.send_feature_report(&b); }
    fn aerox_w(&self, wireless: bool, bytes: &mut [u8]) {
        if wireless { bytes[0] |= 0x40; }
        self.w(bytes, 64);
        if wireless { hid_read(&self.dev, 250); }
    }
    fn siberia(&self, data: &[u8]) {
        let mut b = vec![0x01, 0x00, data[0], (data.len() - 1) as u8];
        b.extend_from_slice(&data[1..]);
        hid_write(&self.dev, &b, 16);
    }
    fn arctis5(&self, zone: u8, x: Rgb) {
        let mut a = [0u8; 37];
        a[0] = 0x06; a[1] = 0x81; a[2] = 0x43; a[3] = 0x01; a[4] = 0x22;
        let _ = self.dev.write(&a);
        a[4] = 0x23;
        let _ = self.dev.write(&a);
        let mut b = [0u8; 37];
        b[0] = 0x06; b[1] = 0x8A; b[2] = 0x42; b[4] = 0x20; b[5] = 0x41;
        b[7] = x[0]; b[8] = x[1]; b[9] = x[2]; b[0x0A] = 0xFF; b[0x0B] = 0x32; b[0x0C] = 0xC8; b[0x0D] = 0xC8;
        let _ = self.dev.write(&b);
        let mut d = [0u8; 37];
        d[0] = 0x06; d[1] = 0x8A; d[2] = 0x42; d[4] = 0x20; d[5] = 0x41; d[6] = 0x08; d[7] = zone; d[8] = 0x01;
        let _ = self.dev.write(&d);
        let mut e = [0u8; 37];
        e[0] = 0x06; e[1] = 0x8A; e[2] = 0x42; e[4] = 0x20; e[5] = 0x60; e[6] = zone;
        let _ = self.dev.write(&e);
        let mut f = [0u8; 37];
        f[0] = 0x06; f[1] = 0x8A; f[2] = 0x42; f[4] = 0x20; f[5] = 0x05;
        let _ = self.dev.write(&f);
    }
    fn nova3(&self, zone: u8, x: Rgb) {
        let mut b = vec![0u8; 521];
        b[0] = 0x06; b[1] = 0xAA; b[2] = if zone == 0 { 0x01 } else { 0x00 };
        b[0x0D] = 0x98; b[0x0E] = 0x3A; b[0x15] = 0x55; b[0x17] = 0x96; b[0x1D] = 0x01; b[0x25] = 0x02;
        b[0x2D] = x[0]; b[0x2E] = x[1]; b[0x2F] = x[2]; b[0x30] = 0xFF;
        let _ = self.dev.write(&b);
        hid_write(&self.dev, &[0x06, 0xA5, if zone == 0 { 0x02 } else { 0x01 }, 0x0A], 64); // select the zone
        hid_write(&self.dev, &[0x06, if zone == 0 { 0x09 } else { 0xA3 }], 64); // apply it
    }
    fn r650(&self, id: u8, c: Rgb) {
        let mut a = [0u8; 60];
        a[0] = 0x03; a[4] = 0x30; a[6] = 0x10; a[7] = 0x27; a[0x16] = 0x01; a[0x1E] = 0x04;
        a[0x1F..0x22].copy_from_slice(&c); a[0x22] = 0xFF; a[0x27] = 0xFF; a[0x29] = 0x54; a[0x2C] = 0xFF; a[0x2D] = 0x54;
        a[0x2E..0x31].copy_from_slice(&c); a[0x31] = 0x56;
        self.w(&a, 61);
        let mut b = [0u8; 60]; b[0] = 0x03; b[2] = 0x30; b[4] = 0x2C; self.w(&b, 61);
        let mut d = [0u8; 60]; d[0] = 0x05; d[2] = id; d[3] = 0xFF; d[8] = 0x5C; self.w(&d, 61);
        let mut e = [0u8; 60]; e[0] = 0x1C; e[2] = 0x55; e[4] = 0x46; self.w(&e, 61);
    }
}

impl Device for Ss {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) {
        match self.p {
            P::Apex if self.gen >= 2 => self.f(&[0x4B], 65),
            P::R100 => self.w(&[0x07, 0x00, 0x01], 10),
            P::R300 => { self.w(&[0x07, 0x01, 0x01], 10); self.w(&[0x07, 0x02, 0x01], 10); }
            P::R3W => { self.f(&[0x2D], 64); self.w(&[0x23, 10], 64); }
            P::R3 => self.w(&[0x06, 0x00, 0x04], 4),
            P::Aerox3 | P::Aerox5 => { self.f(&[0x2D], 65); self.w(&[0x23, 0x64], 65); }
            P::AeroxW(wl, _) => { self.f(&[0x2D], 64); let mut b = [0u8; 63]; b[0] = 0x23; b[1] = 10; self.aerox_w(wl, &mut b); }
            P::Apex3E => self.w(&[0x23, 0x10], 65),
            P::ApexM => {
                // the third report repeats the first with byte 7 still set from the second, as OpenRGB sends it
                self.f(&[0x00, 0x00, 0x00, 0x01, 0x00, 0x85], 513);
                self.f(&[0x00, 0x00, 0x00, 0x03, 0x01, 0x00, 0xFF], 513);
                self.f(&[0x00, 0x00, 0x00, 0x01, 0x00, 0x85, 0xFF], 513);
            }
            _ => {}
        }
        self.last = None;
    }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let c = |i: usize| colors.get(i).copied().unwrap_or([0, 0, 0]);
        match self.p {
            P::Apex => {
                let len = if matches!(self.pid, 0x1634 | 0x1620) { 513 } else { 643 };
                let n = APEX_KEYS.len().min(colors.len()).min((len - 3) / 4);
                let id = if self.gen >= 1 { if matches!(self.pid, 0x1630 | 0x1632 | 0x1644 | 0x1646) { 0x61 } else { 0x40 } } else { 0x3A };
                let mut b = vec![id, n as u8];
                for i in 0..n { b.push(APEX_KEYS[i]); b.extend(c(i)); }
                self.f(&b, len);
            }
            P::Apex3T => {
                self.w(&[0x0A, 0x00, 0x64], 33);
                let mut b = vec![0x0B, 0x00];
                for i in 0..10 { b.extend(c(i)); }
                self.w(&b, 33);
            }
            P::Apex3E => { let mut b = vec![0x21, 0xFF]; for i in 0..8 { b.extend(c(i)); } self.w(&b, 65); }
            P::ApexM => {
                let mut b = vec![0x00, 0x00, 0x01, 0x8E, 0x01, 0x03, 0x06, 0x16];
                for &k in APEX_M_KEYS.iter() { if k == 255 { b.extend([0xFF, 0x32, 0x00]); } else { b.extend(c(k as usize)); } }
                self.f(&b, 513);
            }
            P::ApexOld => {
                let mut b = vec![0x07, 0x00];
                for i in 0..5 { b.extend(c(i)); b.push(0x08); }
                self.w(&b, 33);
            }
            P::Siberia => {
                let x = c(0);
                self.siberia(&[0x95, 0x80, 0xBF]);
                self.siberia(&[0x80, 0x52, 0x20]);
                self.siberia(&[0x83, x[0], x[1], x[2]]);
                self.siberia(&[0x93, 0x03, 0x80]);
            }
            P::Arctis5 => for z in 0..2u8 { if self.last.as_ref().map(|l| l.get(z as usize) != Some(&c(z as usize))).unwrap_or(true) { self.arctis5(z, c(z as usize)); } },
            P::Nova3 => for z in 0..2u8 { if self.last.as_ref().map(|l| l.get(z as usize) != Some(&c(z as usize))).unwrap_or(true) { self.nova3(z, c(z as usize)); } },
            P::R100 => { let x = c(0); self.w(&[0x05, 0x00, x[0], x[1], x[2]], 10); }
            P::R300 => for z in 0..2 { let x = c(z); self.w(&[0x08, z as u8 + 1, x[0], x[1], x[2]], 10); },
            P::R600 => for (i, id) in [1u8, 0, 2, 4, 6, 3, 5, 7].iter().enumerate() { let x = c(i); hid_write(&self.dev, &[0x1C, 0x27, 0x00, 1 << id, x[0], x[1], x[2]], 7); },
            P::R650 => for (i, id) in [0x11u8, 0x10, 0x12, 0x14, 0x16, 0x13, 0x15, 0x17].iter().enumerate() { self.r650(*id, c(i)); },
            P::R700 => for z in 0..2u8 {
                let x = c(z as usize);
                let mut b = vec![0u8; 579];
                b[1] = 0x05; b[3] = z; b[4..7].copy_from_slice(&x); b[0x0C] = z; b[0x0D] = 0x01;
                let _ = self.dev.send_feature_report(&b);
            },
            P::Sensei => for z in 0..2u8 {
                let x = c(z as usize);
                let mut a = [0u8; 65];
                a[0] = 0x5B; a[2] = z; a[0x13] = 0x01; a[0x1B] = 0x01;
                a[0x1C..0x1F].copy_from_slice(&x); a[0x1F..0x22].copy_from_slice(&x);
                self.w(&a, 66);
            },
            P::R3 => for z in 0..4u8 { let x = c(z as usize); self.w(&[0x05, 0x00, z + 1, x[0], x[1], x[2], 0x64], 8); },
            P::R3W => { let x = c(0); self.w(&[0x13, 0x01, x[0], x[1], x[2]], 64); }
            P::R5 => { let mut b = vec![0x21, 0xFF, 0x03]; for i in 0..10 { b.extend(c(i)); } self.f(&b, 64); }
            P::Aerox3 => for z in 0..3usize {
                let mut b = vec![0u8; 64];
                b[0] = 0x21; b[1] = 1 << z; b[2 + z * 3..5 + z * 3].copy_from_slice(&c(z));
                self.w(&b, 65);
            },
            P::Aerox5 => for z in 0..4usize {
                let mut b = vec![0u8; 64];
                let (cmd, mask, off) = [(0x21, 1, 2), (0x21, 2, 5), (0x21, 4, 8), (0x26, 1, 3)][z];
                b[0] = cmd; b[1] = mask; b[off..off + 3].copy_from_slice(&c(z));
                self.w(&b, 65);
                sleep_ms(2);
            },
            P::AeroxW(wl, nine) => for z in 0..if nine { 4 } else { 3 } {
                let mut b = [0u8; 63];
                b[0] = 0x21; b[1] = 0x01; b[2] = z as u8;
                if z == 3 { b[0] = 0x26; b[2] = 0; }
                b[3..6].copy_from_slice(&c(z));
                self.aerox_w(wl, &mut b);
            },
            P::Qck => {
                let mut b = vec![0u8; 525];
                b[1] = 0x0E; b[3] = 0x02; b[8] = 0xFF; b[9] = 0x32; b[0x0A] = 0xC8; b[0x0E] = 0x01; b[0x14] = 0xFF; b[0x15] = 0x32; b[0x16] = 0xC8;
                b[0x19] = 0x01; b[0x1A] = 0x01; b[0x1C] = 0x01;
                b[5..8].copy_from_slice(&c(0)); b[0x11..0x14].copy_from_slice(&c(1));
                let _ = self.dev.send_feature_report(&b);
                self.w(&[0x0D], 65);
            }
        }
        self.last = Some(colors.to_vec());
    }
    fn close(&mut self) { if self.p == P::Apex { self.w(&[self.reset], 65); } }
}

fn zones(p: P) -> Vec<Zone> {
    let one = |n: &str| Zone::fixed(n, 0, 1);
    match p {
        P::Apex => vec![Zone::fixed("Keyboard", 1, 112)],
        P::Apex3T => vec![Zone::fixed("Keyboard", 1, 10)],
        P::Apex3E => vec![Zone::fixed("Keyboard", 1, 8)],
        P::ApexM => vec![Zone::fixed("Keyboard", 1, 112)],
        P::ApexOld => vec![one("QWERTY"), one("TenKey"), one("Function Keys"), one("MX Keys"), one("Logo")],
        P::Siberia => vec![one("Headset")],
        P::Arctis5 => vec![one("Left"), one("Right")],
        P::Nova3 => vec![Zone::fixed("Headset", 1, 2)],
        P::R100 => vec![one("Logo")],
        P::R300 | P::Sensei | P::R700 => vec![one("Logo"), one("Scroll Wheel")],
        P::R600 | P::R650 => vec![one("Logo"), one("Scroll Wheel"), Zone::fixed("Sides (left top to bottom, then right)", 1, 6)],
        P::R3 => vec![one("Front"), one("Middle"), one("Rear"), one("Logo")],
        P::R3W => vec![one("Scroll Wheel")],
        P::R5 => vec![Zone::fixed("Mouse", 1, 10)],
        P::Aerox3 | P::AeroxW(_, false) => vec![one("Front"), one("Middle"), one("Rear")],
        P::Aerox5 | P::AeroxW(_, true) => vec![one("Front"), one("Middle"), one("Rear"), one("Reactive")],
        P::Qck => vec![Zone::fixed("Mousemat", 1, 2)],
    }
}

/// Apex Pro TKL / Apex 9 boards on firmware 1.19.7 or later use the 2023 commands.
fn apex_new_firmware(dev: &HidDevice) -> bool {
    hid_write(dev, &[0x00, 0x90], 65);
    let r = hid_read(dev, 50);
    let s: String = r.iter().filter(|b| b.is_ascii_graphic() || **b == b' ').map(|b| *b as char).collect();
    let v: Vec<u32> = s.split(|ch: char| !ch.is_ascii_digit()).filter(|x| !x.is_empty()).take(3).filter_map(|x| x.parse().ok()).collect();
    v.len() == 3 && (v[0], v[1], v[2]) >= (1, 19, 7)
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        if d.vendor_id() != 0x1038 { continue; }
        let Some(&(pid, name, p, iface, page)) = MODELS.iter().find(|m| m.0 == d.product_id()) else { continue };
        if d.interface_number() != iface || (page != 0 && d.usage_page() != page) || (page != 0 && d.usage() != 1) { continue; }
        if !seen.insert((pid, d.serial_number().unwrap_or("").to_string(), d.interface_number())) { continue; }
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => {
                let mut gen = match pid { 0x1634 | 0x1620 | 0x1628 => 1, 0x1630 | 0x1632 | 0x1642 | 0x1644 | 0x1646 => 2, _ => 0 };
                if p == P::Apex && matches!(pid, 0x1614 | 0x1634 | 0x1620) && apex_new_firmware(&dev) { gen = 2; }
                let n_zones = zones(p);
                let kind = match p { P::Apex | P::Apex3T | P::Apex3E | P::ApexM | P::ApexOld => "Keyboard", P::Qck => "Mousemat", P::Siberia | P::Arctis5 | P::Nova3 => "Headset", _ => "Mouse" };
                out.push(Detected::Ok(Box::new(Ss { dev, p, pid, gen, reset: if gen >= 2 { 0x41 } else { 0x3B }, last: None, info: Info {
                    name: name.into(), vendor: "SteelSeries".into(), kind: kind.into(), description: name.into(),
                    location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                    zones: n_zones, modes: vec![Mode::direct(-1)], min_frame_ms: if p == P::R650 { 150 } else if matches!(p, P::Siberia | P::Arctis5 | P::Nova3) { 100 } else if matches!(p, P::AeroxW(true, _)) { 60 } else { 33 }, ..Default::default()
                } })));
            }
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close SteelSeries GG first)"))),
        }
    }
    out
}
