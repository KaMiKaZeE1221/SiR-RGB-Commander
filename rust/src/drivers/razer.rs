//! Razer Chroma keyboards, mice, mousemats, headsets, keypads, laptops and accessories (USB HID 1532:xxxx), from
//! OpenRGB's RazerController and its device table. 91-byte feature reports:
//!   <report id> <status> <transaction id> <remaining 2> <protocol> <data size> <class> <command> <80 args> <crc> 00
//!   crc = XOR of bytes 3..88.
//!   Frames: standard matrix 03 0B FF row start stop RGB…; extended matrix 0F 03 00 00 row start stop RGB…;
//!   linear 03 0C start stop RGB…; then "custom frame" mode: 03 0A 05 00 (standard / linear) or 0F 02 00 00 08 (extended).
//!   Older single-LED devices use 03 01 00 <led> R G B and 03 02 00 <led> 00.
//! Wireless devices paired through a Razer dongle other than their own are not listed yet.
use super::{path_of, Ctx};
use crate::device::{sleep_ms, Battery, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

struct D { name: &'static str, pid: u16, kind: &'static str, matrix: u8, txid: u8, rows: usize, cols: usize, iface: i32, page: u16, usage: u16, zones: &'static [(&'static str, u32, usize)] }

const DEVICES: &[D] = &[
    D { name: "Razer BlackWidow 2019", pid: 0x0241, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer BlackWidow Chroma", pid: 0x0203, kind: "Keyboard", matrix: 1, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Blackwidow Chroma Overwatch", pid: 0x0211, kind: "Keyboard", matrix: 1, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer BlackWidow Chroma Tournament Edition", pid: 0x0209, kind: "Keyboard", matrix: 1, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer BlackWidow Chroma V2", pid: 0x0221, kind: "Keyboard", matrix: 1, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer BlackWidow Elite", pid: 0x0228, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Blackwidow V3", pid: 0x024E, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 22, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer BlackWidow V3 Pro (Wired)", pid: 0x025A, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer BlackWidow V3 Pro (Wireless)", pid: 0x025C, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 22, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer BlackWidow V3 TKL", pid: 0x0A24, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 18, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 108)] },
    D { name: "Razer BlackWidow V3 Mini (Wired)", pid: 0x0258, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 5, cols: 16, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 80)] },
    D { name: "Razer BlackWidow V3 Mini (Wireless)", pid: 0x0271, kind: "Keyboard", matrix: 2, txid: 0x9F, rows: 5, cols: 16, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 80)] },
    D { name: "Razer Blackwidow V4 Pro 75% (Wired)", pid: 0x02B3, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 18, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 108)] },
    D { name: "Razer Blackwidow V4 Pro 75% (Wireless)", pid: 0x02B4, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 18, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 108)] },
    D { name: "Razer Blackwidow V4 75% (Wired)", pid: 0x02A5, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 18, iface: 3, page: 0x01, usage: 0x00, zones: &[("Keyboard", 2, 108)] },
    D { name: "Razer Blackwidow V4 X", pid: 0x0293, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Blackwidow V4 TKL (Wired)", pid: 0x02D7, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 18, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 108)] },
    D { name: "Razer Blackwidow V4 TKL (Wireless)", pid: 0x02D5, kind: "Keyboard", matrix: 2, txid: 0x9F, rows: 6, cols: 18, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 108)] },
    D { name: "Razer Blackwidow V4 Low Profile TKL (Wired)", pid: 0x02D4, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 18, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 108)] },
    D { name: "Razer Blackwidow V4 Low Profile TKL (Wireless)", pid: 0x02D2, kind: "Keyboard", matrix: 2, txid: 0x9F, rows: 6, cols: 18, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 108)] },
    D { name: "Razer BlackWidow X Chroma", pid: 0x0216, kind: "Keyboard", matrix: 1, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer BlackWidow X Chroma Tournament Edition", pid: 0x021A, kind: "Keyboard", matrix: 1, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Cynosa Chroma", pid: 0x022A, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Cynosa v2", pid: 0x025E, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Cynosa Lite", pid: 0x023F, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 0, 1)] },
    D { name: "Razer Ornata Chroma", pid: 0x021E, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Ornata Chroma V2", pid: 0x025D, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Ornata V3", pid: 0x028F, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 1, cols: 10, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 1, 10)] },
    D { name: "Razer Ornata V3 rev2", pid: 0x02A1, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 1, cols: 10, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 1, 10)] },
    D { name: "Razer Ornata V3 TKL", pid: 0x02A3, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 1, cols: 8, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 0, 8)] },
    D { name: "Razer Ornata V3 X", pid: 0x0294, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 1, cols: 1, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 0, 1)] },
    D { name: "Razer Ornata V3 X Rev2", pid: 0x02A2, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 1, cols: 1, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 0, 1)] },
    D { name: "Razer DeathStalker Chroma", pid: 0x0204, kind: "Keyboard", matrix: 3, txid: 0x3F, rows: 1, cols: 12, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 1, 12)] },
    D { name: "Razer Deathstalker V2", pid: 0x0295, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 22, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer DeathStalker V2 Pro TKL (Wired)", pid: 0x0298, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 6, cols: 17, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 102)] },
    D { name: "Razer DeathStalker V2 Pro TKL (Wireless)", pid: 0x0296, kind: "Keyboard", matrix: 2, txid: 0x9F, rows: 6, cols: 17, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 102)] },
    D { name: "Razer DeathStalker V2 Pro (Wireless)", pid: 0x0290, kind: "Keyboard", matrix: 2, txid: 0x9F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer DeathStalker V2 Pro (Wired)", pid: 0x0292, kind: "Keyboard", matrix: 2, txid: 0x9F, rows: 6, cols: 22, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Huntsman", pid: 0x0227, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Huntsman Elite", pid: 0x0226, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 9, cols: 22, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 132), ("Underglow", 2, 66)] },
    D { name: "Razer Huntsman V2 Analog", pid: 0x0266, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 9, cols: 22, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 132), ("Underglow", 2, 66)] },
    D { name: "Razer Huntsman Mini", pid: 0x0257, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 5, cols: 15, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 75)] },
    D { name: "Razer Huntsman Mini Analog", pid: 0x0282, kind: "Keyboard", matrix: 2, txid: 0x1F, rows: 5, cols: 15, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 75)] },
    D { name: "Razer Huntsman Tournament Edition", pid: 0x0243, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 18, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 108)] },
    D { name: "Razer Huntsman V2 TKL", pid: 0x026B, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 17, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 102)] },
    D { name: "Razer Huntsman V2", pid: 0x026C, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 22, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Huntsman V3 Pro", pid: 0x02A6, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 22, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Huntsman V3 Pro TKL White", pid: 0x02A7, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 19, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 114)] },
    D { name: "Razer Huntsman V3 HE Magnetic Mini", pid: 0x02E4, kind: "Keyboard", matrix: 2, txid: 0x3F, rows: 6, cols: 22, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Keyboard", 2, 132)] },
    D { name: "Razer Blade (2016)", pid: 0x020F, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade (Late 2016)", pid: 0x0224, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2018 Advanced)", pid: 0x0233, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2018 Base)", pid: 0x023B, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2018 Mercury)", pid: 0x0240, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2019 Advanced)", pid: 0x023A, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2019 Base)", pid: 0x0246, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 1, cols: 1, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 0, 1)] },
    D { name: "Razer Blade 15 (2019 Mercury)", pid: 0x0245, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2019 Studio)", pid: 0x024D, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2020 Advanced)", pid: 0x0253, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2020 Base)", pid: 0x0255, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 1, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 1, 16)] },
    D { name: "Razer Blade (Late 2020)", pid: 0x0268, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2021 Advanced)", pid: 0x026D, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2021 Base)", pid: 0x026F, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 1, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 1, 16)] },
    D { name: "Razer Blade 15 (2021 Base)", pid: 0x027A, kind: "Laptop", matrix: 1, txid: 0x1F, rows: 1, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 1, 16)] },
    D { name: "Razer Blade 15 (Late 2021 Advanced)", pid: 0x0276, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 14 (2021)", pid: 0x0270, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 14 (2022)", pid: 0x028C, kind: "Laptop", matrix: 1, txid: 0x1F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 14 (2023)", pid: 0x029D, kind: "Laptop", matrix: 1, txid: 0x1F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade 15 (2022)", pid: 0x028A, kind: "Laptop", matrix: 1, txid: 0x1F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Book 13 (2020)", pid: 0x026A, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Pro (2016)", pid: 0x0210, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 25, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 150)] },
    D { name: "Razer Blade Pro (2017)", pid: 0x0225, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 25, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 150)] },
    D { name: "Razer Blade Pro (2017 FullHD)", pid: 0x022F, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 25, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 150)] },
    D { name: "Razer Blade Pro (2019)", pid: 0x0234, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Pro (Late 2019)", pid: 0x024C, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Pro 17 (2020)", pid: 0x0256, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Pro 17 (2021)", pid: 0x0279, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Stealth (2016)", pid: 0x0205, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Stealth (Late 2016)", pid: 0x0220, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Stealth (2017)", pid: 0x022D, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Stealth (Late 2017)", pid: 0x0232, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Stealth (2019)", pid: 0x0239, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 6, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 2, 96)] },
    D { name: "Razer Blade Stealth (Late 2019)", pid: 0x024A, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 1, cols: 1, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 0, 1)] },
    D { name: "Razer Blade Stealth (2020)", pid: 0x0252, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 1, cols: 1, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 0, 1)] },
    D { name: "Razer Blade Stealth (Late 2020)", pid: 0x0259, kind: "Laptop", matrix: 1, txid: 0x3F, rows: 1, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keyboard", 1, 16)] },
    D { name: "Razer Abyssus Elite DVa Edition", pid: 0x006A, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Abyssus Essential", pid: 0x006B, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Basilisk", pid: 0x0064, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer Basilisk Essential", pid: 0x0065, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Basilisk Ultimate", pid: 0x0086, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 14, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("Left LED Strip", 1, 8), ("Right LED Strip", 1, 4)] },
    D { name: "Razer Basilisk Ultimate (Wireless)", pid: 0x0088, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 14, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("Left LED Strip", 1, 8), ("Right LED Strip", 1, 4)] },
    D { name: "Razer Basilisk V2", pid: 0x0085, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1)] },
    D { name: "Razer Basilisk V3", pid: 0x0099, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 11, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("LED Strip", 1, 9)] },
    D { name: "Razer Basilisk V3 35K", pid: 0x00CB, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 11, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("LED Strip", 1, 9)] },
    D { name: "Razer Basilisk V3 Pro (Wired)", pid: 0x00AA, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 13, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("LED Strip", 1, 11)] },
    D { name: "Razer Basilisk V3 Pro (Wireless)", pid: 0x00AB, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 13, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("LED Strip", 1, 11)] },
    D { name: "Razer Basilisk V3 Pro 35K (Wired)", pid: 0x00CC, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 13, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("LED Strip", 1, 11)] },
    D { name: "Razer Basilisk V3 Pro 35K (Wireless)", pid: 0x00CD, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 13, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("LED Strip", 1, 11)] },
    D { name: "Razer Basilisk V3 Pro 35K Phantom Green Edition (Wired)", pid: 0x00D6, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 13, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("LED Strip", 1, 11)] },
    D { name: "Razer Basilisk V3 Pro 35K Phantom Green Edition (Wireless)", pid: 0x00D7, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 13, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("LED Strip", 1, 11)] },
    D { name: "Razer Basilisk V3 X HyperSpeed", pid: 0x00B9, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1)] },
    D { name: "Razer Basilisk V4 Pro (Wired)", pid: 0x00E2, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 13, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("LED Strip", 1, 5)] },
    D { name: "Razer Basilisk V4 Pro (Wireless)", pid: 0x00E3, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 13, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("LED Strip", 1, 5)] },
    D { name: "Razer Cobra", pid: 0x00A3, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Cobra Pro (Wired)", pid: 0x00AF, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 11, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("Underglow", 1, 9)] },
    D { name: "Razer Cobra Pro (Wireless)", pid: 0x00B0, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 11, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("Underglow", 1, 9)] },
    D { name: "Razer DeathAdder Chroma", pid: 0x0043, kind: "Mouse", matrix: 5, txid: 0x1F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer DeathAdder Elite", pid: 0x005C, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer DeathAdder Essential", pid: 0x006E, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer DeathAdder Essential V2", pid: 0x0098, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer DeathAdder Essential (White Edition)", pid: 0x0071, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer DeathAdder V2", pid: 0x0084, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1)] },
    D { name: "Razer DeathAdder V2 Mini", pid: 0x008C, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer DeathAdder V2 (Wired)", pid: 0x007C, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer DeathAdder V2 (Wireless)", pid: 0x007D, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Diamondback Chroma", pid: 0x004C, kind: "Mouse", matrix: 3, txid: 0x3F, rows: 1, cols: 21, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 19), ("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer Lancehead 2017 (Wired)", pid: 0x0059, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 16, iface: 0, page: 0x01, usage: 0x02, zones: &[("Right LED Strip", 1, 7), ("Left LED Strip", 1, 7), ("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer Lancehead 2017 (Wireless)", pid: 0x005A, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 16, iface: 0, page: 0x01, usage: 0x02, zones: &[("Right LED Strip", 1, 7), ("Left LED Strip", 1, 7), ("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer Lancehead 2019 (Wired)", pid: 0x0070, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 16, iface: 0, page: 0x01, usage: 0x02, zones: &[("Right LED Strip", 1, 7), ("Left LED Strip", 1, 7), ("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer Lancehead 2019 (Wireless)", pid: 0x006F, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 16, iface: 0, page: 0x01, usage: 0x02, zones: &[("Right LED Strip", 1, 7), ("Left LED Strip", 1, 7), ("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer Lancehead Tournament Edition", pid: 0x0060, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 16, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("Right LED Strip", 1, 7), ("Left LED Strip", 1, 7)] },
    D { name: "Razer Leviathan V2", pid: 0x0532, kind: "Speaker", matrix: 2, txid: 0x1F, rows: 2, cols: 9, iface: 2, page: 0x0C, usage: 0x01, zones: &[("Speaker Underglow", 1, 18)] },
    D { name: "Razer Leviathan V2 X", pid: 0x054A, kind: "Speaker", matrix: 2, txid: 0x1F, rows: 1, cols: 14, iface: 0, page: 0x0C, usage: 0x01, zones: &[("Speaker Underglow", 1, 14)] },
    D { name: "Razer Mamba 2012 (Wired)", pid: 0x0024, kind: "Mouse", matrix: 5, txid: 0x3F, rows: 1, cols: 15, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 1, 1)] },
    D { name: "Razer Mamba 2012 (Wireless)", pid: 0x0025, kind: "Mouse", matrix: 5, txid: 0x3F, rows: 1, cols: 15, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 1, 1)] },
    D { name: "Razer Mamba 2015 (Wired)", pid: 0x0044, kind: "Mouse", matrix: 3, txid: 0x3F, rows: 1, cols: 15, iface: 0, page: 0x01, usage: 0x02, zones: &[("Chroma Zone", 1, 15)] },
    D { name: "Razer Mamba (Wireless)", pid: 0x0045, kind: "Mouse", matrix: 3, txid: 0x3F, rows: 1, cols: 15, iface: 0, page: 0x01, usage: 0x02, zones: &[("Chroma Zone", 1, 15)] },
    D { name: "Razer Mamba 2018 (Wired)", pid: 0x0073, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel Zone", 0, 1), ("Logo Zone", 0, 1)] },
    D { name: "Razer Mamba 2018 (Wireless)", pid: 0x0072, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel Zone", 0, 1), ("Logo Zone", 0, 1)] },
    D { name: "Razer Mamba Elite", pid: 0x006C, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 20, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("Left LED Strip", 1, 9), ("Right LED Strip", 1, 9)] },
    D { name: "Razer Mamba Tournament Edition", pid: 0x0046, kind: "Mouse", matrix: 3, txid: 0x3F, rows: 1, cols: 16, iface: 0, page: 0x01, usage: 0x02, zones: &[("Left LED Strip", 1, 7), ("Right LED Strip", 1, 7), ("Logo", 0, 1), ("Scroll Wheel", 0, 1)] },
    D { name: "Razer Mamba Hyperflux (Wired)", pid: 0x0069, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1)] },
    D { name: "Razer Naga Chroma", pid: 0x0053, kind: "Mouse", matrix: 3, txid: 0x3F, rows: 1, cols: 3, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Classic", pid: 0x0093, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 3, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Hex V2", pid: 0x0050, kind: "Mouse", matrix: 1, txid: 0x3F, rows: 1, cols: 3, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Left Handed", pid: 0x008D, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 3, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Trinity", pid: 0x0067, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 3, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Pro (Wired)", pid: 0x008F, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 3, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Pro (Wireless)", pid: 0x0090, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 3, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Pro V2 (Wired)", pid: 0x00A7, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Pro V2 (Wireless)", pid: 0x00A8, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Pro V3 (Wired)", pid: 0x00E7, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 3, iface: -1, page: 0x01, usage: 0x03, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Naga Pro V3 (Wireless)", pid: 0x00E8, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 3, iface: -1, page: 0x01, usage: 0x03, zones: &[("Logo", 0, 1), ("Scroll Wheel", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Viper 8kHz", pid: 0x0091, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Viper Mini", pid: 0x008A, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Viper Ultimate (Wired)", pid: 0x007A, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Viper Ultimate (Wireless)", pid: 0x007B, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Viper", pid: 0x0078, kind: "Mouse", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Logo", 0, 1)] },
    D { name: "Razer Naga Epic Chroma", pid: 0x003E, kind: "Mouse", matrix: 5, txid: 0x1F, rows: 1, cols: 2, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Numpad", 0, 1)] },
    D { name: "Razer Orbweaver Chroma", pid: 0x0207, kind: "Keypad", matrix: 5, txid: 0x3F, rows: 4, cols: 5, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keypad", 2, 20)] },
    D { name: "Razer Tartarus Chroma", pid: 0x0208, kind: "Keypad", matrix: 5, txid: 0x1F, rows: 1, cols: 1, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keypad", 0, 1)] },
    D { name: "Razer Tartarus Pro", pid: 0x0244, kind: "Keypad", matrix: 2, txid: 0x1F, rows: 1, cols: 21, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keypad", 2, 20), ("Keypad LED 20", 0, 1)] },
    D { name: "Razer Tartarus V2", pid: 0x022B, kind: "Keypad", matrix: 2, txid: 0x1F, rows: 4, cols: 6, iface: 2, page: 0x01, usage: 0x02, zones: &[("Keypad", 2, 24)] },
    D { name: "Razer Firefly", pid: 0x0C00, kind: "Mousemat", matrix: 3, txid: 0x3F, rows: 1, cols: 15, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 15)] },
    D { name: "Razer Firefly Hyperflux", pid: 0x0068, kind: "Mousemat", matrix: 2, txid: 0x3F, rows: 1, cols: 14, iface: 0, page: 0x01, usage: 0x02, zones: &[("Scroll Wheel", 0, 1), ("Logo", 0, 1), ("Mousemat", 1, 12)] },
    D { name: "Razer Firefly V2", pid: 0x0C04, kind: "Mousemat", matrix: 2, txid: 0x3F, rows: 1, cols: 19, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 19)] },
    D { name: "Razer Firefly V2 Pro", pid: 0x0C08, kind: "Mousemat", matrix: 2, txid: 0x1F, rows: 1, cols: 17, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 17)] },
    D { name: "Razer Goliathus", pid: 0x0C01, kind: "Mousemat", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 0, 1)] },
    D { name: "Razer Goliathus Chroma 3XL", pid: 0x0C06, kind: "Mousemat", matrix: 2, txid: 0x1F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 0, 1)] },
    D { name: "Razer Goliathus Extended", pid: 0x0C02, kind: "Mousemat", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 0, 1)] },
    D { name: "Razer Strider Chroma", pid: 0x0C05, kind: "Mousemat", matrix: 2, txid: 0x3F, rows: 1, cols: 19, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 19)] },
    D { name: "Razer Kraken Kitty Edition", pid: 0x0F19, kind: "Headset", matrix: 2, txid: 0x1F, rows: 1, cols: 4, iface: 1, page: 0x01, usage: 0x03, zones: &[("Headset", 1, 4)] },
    D { name: "Razer Tiamat 7.1 V2", pid: 0x0F03, kind: "Headset", matrix: 2, txid: 0x3F, rows: 1, cols: 17, iface: 0, page: 0x00, usage: 0x00, zones: &[("Controller", 1, 15), ("Headset Left", 0, 1), ("Headset Right", 0, 1)] },
    D { name: "Razer Core", pid: 0x0215, kind: "GPU", matrix: 1, txid: 0x3F, rows: 1, cols: 9, iface: 0, page: 0xFF00, usage: 0x01, zones: &[("Side Window Lights", 0, 1), ("LED Strip", 1, 8)] },
    D { name: "Razer Core X", pid: 0x0F1A, kind: "GPU", matrix: 2, txid: 0x3F, rows: 1, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Side Window Lights", 0, 1), ("LED Strip", 1, 15)] },
    D { name: "Razer Chroma Mug Holder", pid: 0x0F07, kind: "Accessory", matrix: 3, txid: 0x3F, rows: 1, cols: 15, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 15)] },
    D { name: "Razer Chroma HDK", pid: 0x0F09, kind: "LED Strip", matrix: 2, txid: 0x3F, rows: 4, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Channel 1", 1, 16), ("Channel 2", 1, 16), ("Channel 3", 1, 16), ("Channel 4", 1, 16)] },
    D { name: "Razer Chroma PC Case Lighting Kit", pid: 0x0F0E, kind: "LED Strip", matrix: 2, txid: 0x3F, rows: 2, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Channel 1", 1, 16), ("Channel 2", 1, 16)] },
    D { name: "Razer Base Station Chroma", pid: 0x0F08, kind: "Headset Stand", matrix: 2, txid: 0x3F, rows: 1, cols: 15, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 15)] },
    D { name: "Razer Mouse Bungee V3 Chroma", pid: 0x0F1D, kind: "Mouse", matrix: 2, txid: 0x1F, rows: 1, cols: 8, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 8)] },
    D { name: "Razer Base Station V2 Chroma", pid: 0x0F20, kind: "Headset Stand", matrix: 2, txid: 0x1F, rows: 1, cols: 8, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 8)] },
    D { name: "Razer Laptop Stand Chroma", pid: 0x0F0D, kind: "LED Strip", matrix: 2, txid: 0x1F, rows: 1, cols: 15, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 15)] },
    D { name: "Razer Laptop Stand Chroma V2", pid: 0x0F2B, kind: "LED Strip", matrix: 2, txid: 0x1F, rows: 1, cols: 15, iface: 0, page: 0x01, usage: 0x02, zones: &[("LED Strip", 1, 15)] },
    D { name: "Razer Mouse Dock Chroma", pid: 0x007E, kind: "Light", matrix: 2, txid: 0x3F, rows: 1, cols: 1, iface: 0, page: 0x01, usage: 0x02, zones: &[("Base", 0, 1)] },
    D { name: "Razer Mouse Dock V2 Pro", pid: 0x00F1, kind: "Light", matrix: 2, txid: 0xFF, rows: 1, cols: 8, iface: 3, page: 0x0C, usage: 0x01, zones: &[("Base", 1, 8)] },
    D { name: "Razer Mouse Dock Pro", pid: 0x00A4, kind: "Light", matrix: 2, txid: 0xFF, rows: 1, cols: 9, iface: 0, page: 0x01, usage: 0x02, zones: &[("Base", 1, 9)] },
    D { name: "Razer Nommo Pro", pid: 0x0518, kind: "Speaker", matrix: 2, txid: 0x3F, rows: 2, cols: 8, iface: 1, page: 0x01, usage: 0x03, zones: &[("Left Speaker", 1, 8), ("Right Speaker", 1, 8)] },
    D { name: "Razer Nommo Pro", pid: 0x0518, kind: "Speaker", matrix: 2, txid: 0x3F, rows: 2, cols: 8, iface: 0, page: 0x01, usage: 0x00, zones: &[("Left Speaker", 1, 8), ("Right Speaker", 1, 8)] },
    D { name: "Razer Nommo Chroma", pid: 0x0517, kind: "Speaker", matrix: 2, txid: 0x3F, rows: 2, cols: 24, iface: 1, page: 0x01, usage: 0x03, zones: &[("Right Speaker", 1, 24), ("Left Speaker", 1, 24)] },
    D { name: "Razer Nommo Chroma", pid: 0x0517, kind: "Speaker", matrix: 2, txid: 0x3F, rows: 2, cols: 24, iface: 0, page: 0x01, usage: 0x00, zones: &[("Right Speaker", 1, 24), ("Left Speaker", 1, 24)] },
    D { name: "Razer Charging Pad Chroma", pid: 0x0F26, kind: "Accessory", matrix: 2, txid: 0x1F, rows: 1, cols: 10, iface: 0, page: 0x0C, usage: 0x01, zones: &[("LED Strip", 1, 10)] },
    D { name: "Lian Li O11 Dynamic - Razer Edition", pid: 0x0F13, kind: "LED Strip", matrix: 2, txid: 0x1F, rows: 4, cols: 16, iface: 2, page: 0x01, usage: 0x02, zones: &[("Case LEDs", 1, 64)] },
    D { name: "Razer Raptor 27 (165 Hz)", pid: 0x0F28, kind: "Monitor", matrix: 2, txid: 0x1F, rows: 1, cols: 12, iface: 0, page: 0x0C, usage: 0x01, zones: &[("Underglow", 1, 12)] },
    D { name: "Razer Seiren Emote", pid: 0x0F1B, kind: "Microphone", matrix: 2, txid: 0x3F, rows: 4, cols: 16, iface: -1, page: 0x0C, usage: 0x01, zones: &[("8-Bit LED Matrix", 2, 64)] },
    D { name: "Razer Thunderbolt 4 Dock Chroma", pid: 0x0F21, kind: "Accessory", matrix: 2, txid: 0x3F, rows: 1, cols: 12, iface: -1, page: 0x0C, usage: 0x01, zones: &[("LED Strip", 1, 12)] },
    D { name: "Razer Thunderbolt 5 Dock Chroma", pid: 0x0F52, kind: "Accessory", matrix: 2, txid: 0x3F, rows: 1, cols: 12, iface: -1, page: 0x0C, usage: 0x01, zones: &[("LED Strip", 1, 12)] },
];

struct Razer { dev: HidDevice, info: Info, d: &'static D, report_id: u8, last: Option<Vec<Rgb>> }

impl Razer {
    fn send(&self, class: u8, cmd: u8, args: &[u8]) {
        self.send_sized(class, cmd, args.len() as u8, args);
    }
    fn send_sized(&self, class: u8, cmd: u8, size: u8, args: &[u8]) {
        let mut b = [0u8; 91];
        b[0] = self.report_id;
        b[2] = self.d.txid;
        b[6] = size;
        b[7] = class;
        b[8] = cmd;
        let n = args.len().min(80);
        b[9..9 + n].copy_from_slice(&args[..n]);
        b[89] = b[3..89].iter().fold(0, |a, x| a ^ x);
        let _ = self.dev.send_feature_report(&b);
    }
    fn frame_row(&self, row: usize, rgb: &[u8]) {
        let stop = (rgb.len() / 3).saturating_sub(1) as u8;
        match self.d.matrix {
            1 => { let mut a = vec![0xFF, row as u8, 0, stop]; a.extend_from_slice(rgb); self.send(0x03, 0x0B, &a); }
            2 => { let mut a = vec![0, 0, row as u8, 0, stop]; a.extend_from_slice(rgb); self.send(0x0F, 0x03, &a); }
            3 => { let mut a = vec![0, stop]; a.extend_from_slice(rgb); self.send_sized(0x03, 0x0C, 0x32, &a); }
            _ => match self.d.pid {
                0x0208 => self.led(0x05, &rgb[0..3]),
                0x0043 => { self.led(0x01, &rgb[0..3]); self.led(0x04, &rgb[3..6]); }
                0x003E => { self.led(0x01, &rgb[0..3]); sleep_ms(1); self.led(0x05, &rgb[3..6]); }
                0x0024 | 0x0025 => self.led(0x01, &rgb[0..3]),
                0x0207 => {
                    if row != 3 { let mut a = vec![0xFF, row as u8 + 1, 1, stop + 1]; a.extend_from_slice(rgb); self.send(0x03, 0x0B, &a); }
                    else {
                        let mut adj = vec![0u8; 18];
                        adj[0..3].copy_from_slice(&rgb[0..3]);
                        let k = (rgb.len() - 3).min(12);
                        adj[6..6 + k].copy_from_slice(&rgb[3..3 + k]);
                        let mut a = vec![0xFF, 4, 1, stop + 2]; a.extend(adj); self.send(0x03, 0x0B, &a);
                    }
                }
                _ => {}
            },
        }
    }
    /// Ask the device something and read its answer: status 02 is success, and the class and command come back as sent.
    fn query(&self, class: u8, cmd: u8, size: u8) -> Option<[u8; 91]> {
        self.send_sized(class, cmd, size, &[]);
        sleep_ms(8);
        let mut b = [0u8; 91];
        b[0] = self.report_id;
        let n = self.dev.get_feature_report(&mut b).ok()?;
        if n < 11 || b[1] != 0x02 || b[7] != class || b[8] != cmd { return None; }
        Some(b)
    }
    fn led(&self, id: u8, rgb: &[u8]) { self.send(0x03, 0x01, &[0x00, id, rgb[0], rgb[1], rgb[2]]); }
    fn custom_mode(&self) {
        match self.d.matrix {
            1 | 3 => self.send(0x03, 0x0A, &[0x05, 0x00]),
            2 => self.send_sized(0x0F, 0x02, 0x0C, &[0x00, 0x00, 0x08]),
            _ => match self.d.pid {
                0x0208 => self.send(0x03, 0x02, &[0x00, 0x05, 0x00]),
                0x0043 => { self.send(0x03, 0x02, &[0x00, 0x01, 0x00]); self.send(0x03, 0x02, &[0x00, 0x04, 0x00]); }
                0x003E => { self.send(0x03, 0x02, &[0x00, 0x01, 0x00]); sleep_ms(1); self.send(0x03, 0x02, &[0x00, 0x05, 0x00]); }
                0x0024 | 0x0025 => self.send(0x03, 0x02, &[0x00, 0x01, 0x00]),
                0x0207 => self.send(0x03, 0x0A, &[0x05, 0x00]),
                _ => {}
            },
        }
    }
}

impl Device for Razer {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    /// Battery level (class 07, command 80) and charging state (07 84), as openrazer reads them: argument 1 is 0-255 and 0 / 1.
    fn battery(&mut self) -> Option<Battery> {
        if !self.d.name.contains("Wireless") { return None; }
        let lvl = self.query(0x07, 0x80, 0x02)?[10];
        let charging = self.query(0x07, 0x84, 0x02).map(|b| b[10] == 1).unwrap_or(false);
        Some(Battery { percent: ((lvl as u32 * 100 + 127) / 255) as u8, charging })
    }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let (rows, cols) = (self.d.rows, self.d.cols);
        for row in 0..rows {
            let rgb: Vec<u8> = (0..cols).flat_map(|c| colors.get(row * cols + c).copied().unwrap_or([0, 0, 0])).collect();
            self.frame_row(row, &rgb);
            sleep_ms(1);
        }
        self.custom_mode();
        self.last = Some(colors.to_vec());
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for info in ctx.hid.device_list() {
        if info.vendor_id() != 0x1532 { continue; }
        let Some(d) = DEVICES.iter().find(|d| d.pid == info.product_id() && (d.iface < 0 || d.iface == info.interface_number())
            && (d.page == 0 || (d.page == info.usage_page() && d.usage == info.usage()))) else { continue };
        if !seen.insert(path_of(info)) { continue; }
        match ctx.hid.open_path(info.path()) {
            Ok(dev) => {
                let r = Razer { dev, d, report_id: if matches!(d.pid, 0x0532 | 0x054A) { 0x07 } else { 0 }, last: None, info: Info {
                    name: d.name.into(), vendor: "Razer".into(), kind: d.kind.into(), description: format!("{} (Razer Chroma)", d.name),
                    location: format!("HID: {}", path_of(info)), serial: info.serial_number().unwrap_or("").into(),
                    zones: d.zones.iter().map(|z| Zone::fixed(z.0, if z.1 == 2 { 1 } else { z.1 }, z.2)).collect(),
                    modes: vec![Mode::direct(-1)], min_frame_ms: if d.rows > 1 { 40 } else { 20 }, ..Default::default()
                } };
                if matches!(d.pid, 0x0F26 | 0x0F07 | 0x0068) { r.send(0x00, 0x04, &[0x03, 0x00]); }
                out.push(Detected::Ok(Box::new(r)));
            }
            Err(e) => out.push(Detected::Err(format!("{}: {e} (close Razer Synapse first)", d.name))),
        }
    }
    out
}
