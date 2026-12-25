//! Graphics card RGB over the display driver's I2C bus: NVIDIA through NVAPI (nvapi64.dll) and AMD through ADL
//! (atiadlxx.dll). Cards are matched by their exact PCI vendor / device / subsystem IDs from OpenRGB's detector
//! list, and each controller is checked with the same harmless probe OpenRGB uses before it is listed.
//! Families: MSI (v1, v2), ASUS Aura, Gigabyte RGB Fusion, Fusion 2 and Fusion 2 Blackwell, EVGA (Pascal, GP102,
//! Turing, Ampere), Palit / Gainward (v1, v2), Colorful (Turing and later), PNY (Lovelace, ARGB Epic-X), Zotac (Turing,
//! v2, Blackwell), Galax / KFA2, Sapphire Nitro Glow (v1, v3), PowerColor Red Devil (v1, v2) and Manli.
//! All untested on real hardware here; MSI Radeon cards stay on the tested msi_gpu_amd driver.
//! Some cards (Zotac v2 / Blackwell, Manli, Red Devil) only have a static mode that the card stores itself, so they
//! are marked slow_direct: the engine sends them a colour only once the lighting settles, not every frame.

use super::msi_gpu_amd::{self as amd, AdapterInfoX2, AdlI2c};
use super::Ctx;
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use libloading::Library;
use std::ffi::c_void;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Debug)]
enum F {
    MsiV1, MsiV2, Aura, Fusion, Fusion2, EvgaV2, EvgaV3, Palit, Colorful, Pny,
    ZotacTuring, ZotacV2, ZotacBw, Galax, SapphireV1, SapphireV3, RedDevilV1, RedDevilV2,
    /// Gigabyte RGB Fusion 2 Blackwell; the layout is OpenRGB's: 0 single zone, 1 gaming, 2 Waterforce,
    /// 3 AORUS Waterforce, 4 AORUS Master 5080, 5 AORUS Master 5090 D V2 Ice.
    FusionBw(u8),
    PalitV1, EvgaV1, EvgaGp102,
    /// PNY ARGB Epic-X; true is the large variant (5080 / 5090).
    PnyEpicX(bool),
    ColorfulTuring, Manli,
}

include!("gpu_cards.rs");

/// Zotac v2 controller version string -> (zones, has external strip header), from OpenRGB's table.
const ZOTAC_V2_VERSIONS: &[(&str, usize, bool)] = &[
    ("N653E-1013", 2, false), ("N653A-1013", 1, false), ("N612E-1011", 2, false), ("N612A-1012", 2, false),
    ("N617E-1011", 3, false), ("N618E-1013", 4, true), ("N618A-1015", 4, true), ("N696E-1040", 1, false),
    ("N675E-1019", 1, true), ("N675E-1062", 1, true), ("N675A-1019", 5, true), ("N675A-1062", 5, true),
];
/// Manli controller versions OpenRGB knows (all one zone).
const MANLI_VERSIONS: &[&str] = &["N675M-1018"];
/// EVGA GP102 lighting chips: (zone name, I2C address, colour registers, "ready" reply, "done" reply).
const GP102_ZONES: [(&str, u8, [u8; 3], u8, u8); 3] = [
    ("Nameplate", 0x4A, [0x09, 0x0A, 0x0B], 0x03, 0x00),
    ("Backplate", 0x2A, [0x30, 0x31, 0x32], 0xE9, 0xE0),
    ("Backplate", 0x4F, [0x30, 0x31, 0x32], 0x03, 0x00),
];

/// Text up to the first NUL, as OpenRGB reads controller version strings.
fn cstr(b: &[u8]) -> String { String::from_utf8_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).into_owned() }

/// Zotac Blackwell version text: up to the first NUL, without trailing 0xFF / space padding, printable ASCII only.
fn zotac_bw_version(b: &[u8]) -> String {
    let mut n = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    while n > 0 && (b[n - 1] == 0xFF || b[n - 1] == b' ') { n -= 1; }
    if n > 0 && b[..n].iter().all(|c| (0x20..=0x7E).contains(c)) { String::from_utf8_lossy(&b[..n]).into_owned() } else { "Unknown".into() }
}

/// UI zones (name, kind, LEDs) of each Fusion 2 Blackwell layout, in OpenRGB's order.
fn fusion_bw_zones(layout: u8) -> Vec<(&'static str, u32, usize)> {
    match layout {
        0 => vec![("Side", 0, 1)],
        1 => vec![("Right fan", 0, 1), ("Left fan", 0, 1), ("Center fan", 0, 1), ("Side", 0, 1)],
        2 => vec![("Waterblock", 0, 1), ("Backplate", 0, 1)],
        3 => vec![("Bottom Logo", 0, 1), ("Radiator Fans", 0, 1), ("Top Logo", 0, 1), ("Side Logo", 0, 1)],
        4 => vec![("Right Fan", 1, 8), ("Left Fan", 1, 8), ("Middle Fan", 1, 8), ("Side Logo", 0, 1), ("Top Logo", 0, 1)],
        _ => vec![("Right Fan", 0, 1), ("Left Fan", 0, 1), ("Middle Fan", 0, 1), ("Backplate", 0, 1), ("Side Logo", 0, 1)],
    }
}

/// Zotac Blackwell zone names by (PCI device, subsystem device); OpenRGB falls back to three generic zones.
fn zotac_bw_zones(dev: u16, sdev: u16) -> Vec<&'static str> {
    match (dev, sdev) {
        (0x2C02, 0x1762) => vec!["Logo", "Side Bar", "Infinity Mirror"],
        (0x2B85, 0x1761) | (0x2B87, 0x2761) => vec!["ZOTAC Gaming", "Logo"],
        _ => vec!["Zone 0", "Zone 1", "Zone 2"],
    }
}

/// PNY ARGB Epic-X LEDs in UI order: (register, LED index within that register).
fn pny_epicx_leds(large: bool) -> Vec<(u8, u8)> {
    let mut v: Vec<(u8, u8)> = (20..24).map(|i| (0x04, i)).collect(); // logo LEDs sit after the front's 20
    v.extend((0..20).map(|i| (0x04, i)));
    v.extend((0..if large { 19 } else { 17 }).map(|i| (0x02, i)));
    if large { v.push((0x0F, 0)); }
    v
}

/// One GPU's I2C bus.
trait Bus: Send + Sync {
    /// Write `data` to the device, with no register byte (a plain I2C write).
    fn raw_write(&self, addr: u8, data: &[u8]) -> bool;
    /// Read `n` bytes with no register byte.
    fn raw_read(&self, addr: u8, n: usize) -> Option<Vec<u8>>;
    /// Read `n` bytes starting at register `reg`.
    fn read_at(&self, addr: u8, reg: u8, n: usize) -> Option<Vec<u8>>;
    fn write_reg(&self, addr: u8, reg: u8, val: u8) -> bool { self.raw_write(addr, &[reg, val]) }
    fn write_block(&self, addr: u8, reg: u8, data: &[u8]) -> bool { let mut b = vec![reg]; b.extend_from_slice(data); self.raw_write(addr, &b) }
    fn read_reg(&self, addr: u8, reg: u8) -> Option<u8> { self.read_at(addr, reg, 1).map(|b| b[0]) }
}

// ---------- AMD (ADL) ----------
struct AdlBus { adl: &'static amd::Adl, adapter: i32 }
impl AdlBus {
    fn xfer(&self, addr: u8, action: i32, offset: u8, data: &mut [u8]) -> bool {
        let mut req = AdlI2c { size: std::mem::size_of::<AdlI2c>() as i32, line: 1, address: (addr as i32) << 1, offset: offset as i32, action, speed: 100, data_size: data.len() as i32, data: data.as_mut_ptr() };
        unsafe { (self.adl.i2c)(self.adl.ctx as *mut c_void, self.adapter, &mut req) == 0 }
    }
}
impl Bus for AdlBus {
    fn raw_write(&self, addr: u8, data: &[u8]) -> bool { let mut b = data.to_vec(); self.xfer(addr, 2, 0, &mut b) }
    fn raw_read(&self, addr: u8, n: usize) -> Option<Vec<u8>> { let mut b = vec![0; n]; self.xfer(addr, 1, 0, &mut b).then_some(b) }
    fn read_at(&self, addr: u8, reg: u8, n: usize) -> Option<Vec<u8>> { let mut b = vec![0; n]; self.xfer(addr, 1, reg, &mut b).then_some(b) }
}

// ---------- NVIDIA (NVAPI) ----------
#[repr(C)]
struct NvI2c {
    version: u32, display_mask: u32, is_ddc_port: u8, dev_address: u8, reg_address: *mut u8, reg_addr_size: u32,
    data: *mut u8, size: u32, speed: u32, speed_khz: u32, port_id: u8, is_port_id_set: u32,
}
type QueryFn = unsafe extern "C" fn(u32) -> *mut c_void;
type InitFn = unsafe extern "C" fn() -> i32;
type EnumFn = unsafe extern "C" fn(*mut usize, *mut i32) -> i32;
type PciFn = unsafe extern "C" fn(usize, *mut u32, *mut u32, *mut u32, *mut u32) -> i32;
type NvI2cFn = unsafe extern "C" fn(usize, *mut NvI2c, *mut u32) -> i32;

struct Nv { _lib: Library, enumerate: EnumFn, pci: PciFn, write: NvI2cFn, read: NvI2cFn }
unsafe impl Send for Nv {}
unsafe impl Sync for Nv {}

fn nvapi() -> Option<&'static Nv> {
    static NV: OnceLock<Option<Nv>> = OnceLock::new();
    NV.get_or_init(|| unsafe {
        let lib = Library::new("nvapi64.dll").ok()?;
        let q: QueryFn = *lib.get::<QueryFn>(b"nvapi_QueryInterface\0").ok()?;
        let get = |id: u32| { let p = q(id); (!p.is_null()).then_some(p) };
        let init: InitFn = std::mem::transmute(get(0x0150_E828)?);
        if init() != 0 { return None; }
        Some(Nv {
            enumerate: std::mem::transmute(get(0xE5AC_921F)?), pci: std::mem::transmute(get(0x2DDF_B66E)?),
            write: std::mem::transmute(get(0x283A_C65A)?), read: std::mem::transmute(get(0x4D7B_0709)?), _lib: lib,
        })
    }).as_ref()
}

struct NvBus { nv: &'static Nv, gpu: usize }
impl NvBus {
    fn xfer(&self, write: bool, addr: u8, reg: Option<u8>, data: &mut [u8]) -> bool {
        let mut r = reg.unwrap_or(0);
        let mut req = NvI2c {
            version: (3 << 16) | std::mem::size_of::<NvI2c>() as u32, display_mask: 0, is_ddc_port: 0, dev_address: addr << 1,
            reg_address: if reg.is_some() { &mut r } else { std::ptr::null_mut() }, reg_addr_size: reg.is_some() as u32,
            data: data.as_mut_ptr(), size: data.len() as u32, speed: 0xFFFF, speed_khz: 0, port_id: 1, is_port_id_set: 1,
        };
        let mut unknown = 0u32;
        unsafe { (if write { self.nv.write } else { self.nv.read })(self.gpu, &mut req, &mut unknown) == 0 }
    }
}
impl Bus for NvBus {
    fn raw_write(&self, addr: u8, data: &[u8]) -> bool { let mut b = data.to_vec(); self.xfer(true, addr, None, &mut b) }
    fn raw_read(&self, addr: u8, n: usize) -> Option<Vec<u8>> { let mut b = vec![0; n]; self.xfer(false, addr, None, &mut b).then_some(b) }
    fn read_at(&self, addr: u8, reg: u8, n: usize) -> Option<Vec<u8>> { let mut b = vec![0; n]; self.xfer(false, addr, Some(reg), &mut b).then_some(b) }
    fn write_reg(&self, addr: u8, reg: u8, val: u8) -> bool { self.xfer(true, addr, Some(reg), &mut [val]) }
    fn write_block(&self, addr: u8, reg: u8, data: &[u8]) -> bool { let mut b = data.to_vec(); self.xfer(true, addr, Some(reg), &mut b) }
}

/// Every GPU with its PCI IDs (vendor, device, subsystem vendor, subsystem device) and bus.
fn gpus() -> Vec<((u16, u16, u16, u16), Arc<dyn Bus>, String)> {
    let mut out: Vec<((u16, u16, u16, u16), Arc<dyn Bus>, String)> = vec![];
    if let Some(nv) = nvapi() {
        let mut handles = [0usize; 64];
        let mut n = 0i32;
        if unsafe { (nv.enumerate)(handles.as_mut_ptr(), &mut n) } == 0 {
            for (i, h) in handles.iter().take(n.clamp(0, 64) as usize).enumerate() {
                let (mut dev, mut sub, mut rev, mut ext) = (0u32, 0u32, 0u32, 0u32);
                if unsafe { (nv.pci)(*h, &mut dev, &mut sub, &mut rev, &mut ext) } != 0 { continue; }
                let ids = ((dev & 0xFFFF) as u16, (dev >> 16) as u16, (sub & 0xFFFF) as u16, (sub >> 16) as u16);
                out.push((ids, Arc::new(NvBus { nv, gpu: *h }), format!("NVIDIA NVAPI I2C, GPU {i}")));
            }
        }
    }
    if let Some(adl) = amd::adl() {
        let (mut num, mut list) = (0i32, std::ptr::null_mut::<AdapterInfoX2>());
        if unsafe { (adl.info)(adl.ctx as *mut c_void, -1, &mut num, &mut list) } == 0 && num > 0 && !list.is_null() {
            let adapters = unsafe { std::slice::from_raw_parts(list, num as usize) };
            let mut buses = std::collections::HashSet::new();
            for a in adapters {
                if !buses.insert(a.bus) { continue; }
                let p = amd::cstr(&a.pnp).to_uppercase();
                let hex = |key: &str, off: usize| p.find(key).and_then(|i| p.get(i + key.len() + off..i + key.len() + off + 4)).and_then(|s| u16::from_str_radix(s, 16).ok());
                let (Some(v), Some(d), Some(sd), Some(sv)) = (hex("VEN_", 0), hex("DEV_", 0), hex("SUBSYS_", 0), hex("SUBSYS_", 4)) else { continue };
                out.push(((v, d, sv, sd), Arc::new(AdlBus { adl, adapter: a.adapter_index }), format!("AMD ADL I2C, adapter {}", a.adapter_index)));
            }
        }
    }
    out
}

/// OpenRGB's presence check for each family. Only reads, except Fusion / Fusion 2 / Fusion 2 Blackwell / Colorful /
/// Zotac / Manli, whose check is the documented "who are you" (or, for Zotac Turing, "lighting on") request that
/// OpenRGB sends. Families OpenRGB lists without a check (EVGA Pascal, PNY Epic-X, Colorful Turing) get one read
/// that OpenRGB also does, which cannot change anything. Returns family data (zone indices, zone counts).
fn probe(bus: &dyn Bus, addr: u8, f: F, sdev: u16) -> Option<Vec<usize>> {
    let one = Some(vec![1]);
    let palit = |bus: &dyn Bus| (0..5).all(|i| bus.read_reg(addr, 0x07 + i) == Some(b"PALIT"[i as usize]));
    match f {
        F::MsiV1 | F::MsiV2 => bus.read_reg(addr, 0x22).and(one),
        F::EvgaV2 => bus.read_reg(addr, 0x60).and(one),
        F::Pny => bus.read_reg(addr, 0x02).and(Some(vec![3])),
        F::Aura => (bus.read_reg(addr, 0x20)? == 0x15 && bus.read_reg(addr, 0x21)? == 0x89).then(|| vec![1]),
        // OpenRGB's v2 check: register 0 reads 0 and the mode register reads below 5 (a failed read counts as below).
        F::Palit => (addr == 0x49 && bus.read_reg(addr, 0x00) == Some(0) && bus.read_reg(addr, 0xE0).map_or(true, |m| m < 5)).then(|| vec![1]),
        // OpenRGB falls back to an SMBus quick write for Gainward v1 cards; the bus here can't do that, so only
        // cards that report the PALIT string are found.
        F::PalitV1 => palit(bus).then(|| vec![1]),
        F::EvgaV1 => bus.read_reg(addr, 0x0C).and(one),
        F::EvgaGp102 => {
            let z: Vec<usize> = (0..3).filter(|i| (0..3).any(|_| matches!(bus.read_reg(GP102_ZONES[*i].1, 0x04), Some(0x1F | 0x91)))).collect();
            (!z.is_empty()).then_some(z)
        }
        F::PnyEpicX(_) => bus.read_reg(addr, 0x81).and(one),
        F::ColorfulTuring => bus.raw_read(addr, 0x1B).and(one),
        F::SapphireV1 | F::SapphireV3 => bus.raw_read(addr, 1).and(one),
        F::Galax => match addr {
            0x32 => (matches!(bus.read_reg(addr, 0x00)?, 0x26 | 0x27) && matches!(bus.read_reg(addr, 0x01)?, 0x10 | 0x20)).then(|| vec![1]),
            0x23 => matches!(bus.read_reg(addr, 0x00)?, 0x27 | 0x30).then(|| vec![1]),
            0x51 => (bus.read_reg(addr, 0x00)? == 0x80).then(|| vec![2]),
            0x50 => (bus.read_reg(addr, 0x00)? == 0x01 && bus.read_reg(addr, 0x01)? == 0x08).then(|| vec![2]),
            _ => None,
        },
        F::RedDevilV1 => (bus.read_at(addr, 0x90, 3)? == [0x01, 0x05, 0x00]).then(|| vec![1]),
        F::RedDevilV2 => { let r = bus.read_at(addr, 0x82, 3)?; (r == [0x01, 0x05, 0x00] || r == [0x01, 0x32, 0x00]).then(|| vec![1]) }
        F::ZotacBw => bus.read_reg(addr, 0x10).and(one),
        F::ZotacTuring => bus.raw_write(addr, &[0xA0, 0xF1, 0x01, 0, 0, 0, 0, 0]).then(|| vec![1]),
        F::ZotacV2 | F::Manli => {
            // Zotac v2: a status read, then the version request. Manli: the version request twice.
            if f == F::ZotacV2 { bus.raw_read(addr, 32)?; } else if !bus.raw_write(addr, &[0xA0, 0xF1, 0, 0, 0, 0, 0, 0]) || bus.raw_read(addr, 32).is_none() { return None; }
            if !bus.raw_write(addr, &[0xA0, 0xF1, 0, 0, 0, 0, 0, 0]) { return None; }
            let v = cstr(&bus.raw_read(addr, 32)?);
            if f == F::Manli { return MANLI_VERSIONS.contains(&v.as_str()).then(|| vec![1]); }
            ZOTAC_V2_VERSIONS.iter().find(|x| x.0 == v).map(|x| vec![x.1, x.2 as usize])
        }
        F::FusionBw(_) => {
            let mut w = [0u8; 64]; w[0] = 0x10; w[1] = 0x01;
            let _ = bus.raw_write(addr, &w); // OpenRGB ignores this write's result and judges by the reply
            let r = bus.raw_read(addr, 4)?;
            (r[0] == 0x01 && (r[1] == 0x01 || r[1] == 0x02) && r[2] == 0x01).then(|| vec![1])
        }
        F::Fusion => {
            let mut w = vec![0xAB, 0, 0, 0]; if addr == 0x62 { w.extend([0; 4]); }
            for b in &w { if !bus.raw_write(addr, &[*b]) { return None; } }
            let r = bus.raw_read(addr, 1)?; let id = bus.raw_read(addr, 1)?;
            let _ = bus.raw_read(addr, 1); let _ = bus.raw_read(addr, 1);
            (r[0] == 0xAB && [0x10, 0x11, 0x12, 0x14].contains(&id[0])).then(|| vec![1])
        }
        F::Fusion2 => {
            if !bus.raw_write(addr, &[0xAB, 0, 0, 0, 0, 0, 0, 0]) { return None; }
            let r = bus.raw_read(addr, 4)?;
            (r[0] == 0xAB && !(r[1] == 0xAB && r[2] == 0xAB && r[3] == 0xAB)).then(|| vec![1; 5])
        }
        F::EvgaV3 => {
            let r = bus.read_at(addr, 0xC0, 10)?;
            let zones: Vec<usize> = (0..4).filter(|z| r[5 + z] > 0 && r[5 + z] != 0xFF).collect();
            (!zones.is_empty()).then_some(zones)
        }
        F::Colorful => {
            let _ = sdev;
            if !bus.raw_write(addr, &[0xAA, 0xEF, 0x81, 0x02, 0x1C, 0x02]) { return None; }
            let r = bus.raw_read(addr, 0x40)?;
            (r[0] == 0xAA && r[1] == 0xEF && r[2] == 0x81).then(|| vec![1])
        }
    }
}

struct Gpu {
    bus: Arc<dyn Bus>, addr: u8, f: F, sdev: u16, zones: Vec<usize>, info: Info, last: Vec<Rgb>, ready: bool,
    /// Fusion 2 Blackwell: the colour the controller last kept for each hardware zone (OpenRGB's zone_color).
    bw: [Rgb; 6],
}

impl Gpu {
    fn w(&self, reg: u8, val: u8) { self.bus.write_reg(self.addr, reg, val); if matches!(self.f, F::MsiV2) { sleep_ms(20); } }
    fn wb(&self, reg: u8, data: &[u8]) {
        self.bus.write_block(self.addr, reg, data);
        // Red Devil controllers need a pause after every block transfer (OpenRGB: 32 ms v1, 50 ms v2).
        match self.f { F::RedDevilV1 => sleep_ms(32), F::RedDevilV2 => sleep_ms(50), _ => {} }
    }
    /// Zotac v2 command packet (OpenRGB's SendCommand) with mode static, speed 0, direction left, no preset.
    fn zotac_v2(&self, on: bool, idle_active: u8, zone: u8, sync: u8, c: Rgb, brightness: u8) {
        let p = [0xA0, on as u8, 0, 0, 0, idle_active, zone, 0x00, c[0], c[1], c[2], 0, brightness, 0, 0, sync, 0, 0, 0, 0, 0];
        self.raw(&p);
    }
    fn raw(&self, data: &[u8]) { self.bus.raw_write(self.addr, data); }
    fn fusion(&self, data: &[u8]) { let mut d = data.to_vec(); d.resize(if self.addr == 0x62 { 8 } else { 4 }, 0); for b in d { self.raw(&[b]); } }
    fn evga2_unlock(&self, on: bool) {
        if on { for v in [0xE5, 0xE9, 0xF5, 0xF9] { self.w(0x0E, v); } } else { self.w(0x08, 0x01); self.w(0x0E, 0xF0); self.w(0x0E, 0xE0); }
    }
    /// Put the controller in static / software colour mode.
    fn init(&mut self) {
        match self.f {
            F::MsiV1 => { self.w(0x26, 0); self.w(0x36, 100); self.w(0x22, 0x13); }
            F::Aura => self.w(0x07, 0x01),
            F::Fusion => self.fusion(&[0x88, 0x01, 0x05, 0x63]),
            F::EvgaV3 => {
                self.wb(0xB2, &[0x04, 0xC6, 0xEB, 0xEA, 0x15]);
                let mut m = [0x09, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];
                for z in &self.zones { m[1 + z] = 0x01; }
                self.wb(0xC0, &m);
            }
            F::Galax if self.addr == 0x32 || self.addr == 0x23 => { self.w(0x05, 0x00); self.w(0x06, 0x01); }
            F::Galax => {
                // Direct = static, sync off; keep the card's brightness (1-3) and speed.
                let b = self.bus.read_reg(self.addr, 0x2D).filter(|b| (1..=3).contains(b)).unwrap_or(3);
                let s = self.bus.read_reg(self.addr, 0x21).filter(|s| *s <= 9).unwrap_or(0);
                self.w(0x27, 0x00); self.w(0x30, 0x01); self.w(0x21, s); self.w(0x22, s); self.w(0x2D, b);
            }
            F::SapphireV1 => { self.w(0x00, 0x04); self.w(0x01, 0x00); }
            F::SapphireV3 => { self.w(0x0F, 0x00); self.w(0x10, 0x06); }
            F::RedDevilV1 => { self.wb(0x12, &[0, 0, 0]); self.wb(0x01, &[0x01, 0xFF, 0x00]); }
            F::RedDevilV2 => { self.wb(0x04, &[0, 0, 0]); self.wb(0x01, &[0x01, 0xFF, 0x00]); }
            F::EvgaV1 => self.w(0x0C, 0x01),
            F::EvgaGp102 => for z in &self.zones { self.bus.write_reg(GP102_ZONES[*z].1, 0x0C, 0x01); },
            F::PnyEpicX(large) => {
                let m = [0x09, 0xFF, 0x00, 0x00, 0, 0, 0];
                self.wb(0x04, &m); self.wb(0x02, &m); if large { self.wb(0x0F, &m); }
            }
            _ => {}
        }
        self.ready = true;
    }
    fn send(&mut self, c: &[Rgb]) {
        let at = |i: usize| c.get(i).copied().unwrap_or_else(|| c.first().copied().unwrap_or([0, 0, 0]));
        let c0 = at(0);
        match self.f {
            F::MsiV1 => { self.w(0x26, 0); self.w(0x30, c0[0]); self.w(0x31, c0[1]); self.w(0x32, c0[2]); }
            F::MsiV2 => {
                self.w(0x2E, 0); self.w(0x22, 0x1C);
                self.w(0x30, c0[0]); self.w(0x31, c0[1]); self.w(0x32, c0[2]);
                self.w(0x36, 100); self.w(0x22, 0x13);
            }
            F::Aura => { self.w(0x04, c0[0]); self.w(0x05, c0[1]); self.w(0x06, c0[2]); if self.sdev == 0x04C4 { self.w(0x0E, 0x01); } }
            F::Fusion => self.fusion(&[0x40, c0[0], c0[1], c0[2]]),
            F::Fusion2 => {
                for z in 0..5u8 {
                    let k = at(z as usize);
                    self.raw(&[0x88, 0x01, 0x02, 0x63, 0x00, z + 1, 0, 0]);
                    let p = match z {
                        0 | 1 => { let (a, b) = (at(0), at(1)); [0xB0, 0x01, a[0], a[1], a[2], b[0], b[1], b[2]] }
                        2 => { let a = at(2); [0xB1, 0x01, a[0], a[1], a[2], 0, 0, 0] }
                        _ => [0x40, k[0], k[1], k[2], z + 1, 0, 0, 0],
                    };
                    self.raw(&p);
                }
            }
            F::EvgaV2 => {
                self.evga2_unlock(true);
                self.w(0x60, 0x01);
                self.w(0x6C, c0[0]); self.w(0x6D, c0[1]); self.w(0x6E, c0[2]); self.w(0x6F, 0x64);
                self.evga2_unlock(false);
            }
            F::EvgaV3 => for (i, z) in self.zones.iter().enumerate() { let k = at(i); self.wb(0xC1 + *z as u8, &[0x04, 0xFF, k[0], k[1], k[2]]); },
            F::Palit => { self.w(0x6C, c0[0]); self.w(0x6D, c0[1]); self.w(0x6E, c0[2]); self.w(0xE0, 0x00); self.w(0x60, 0x01); self.w(0xE2, 0x02); }
            F::Colorful => {
                let mut p = if self.sdev == 0x1200 || self.sdev == 0x1301 {
                    let mut p = vec![0xAA, 0xEF, 0x01, 0x04, 0x88, 0x26];
                    for _ in 0..38 { p.extend(c0); }
                    p.extend([0, 0]); p
                } else { vec![0xAA, 0xEF, 0x12, 0x03, 0x01, 0xFF, c0[0], c0[1], c0[2], 0, 0] };
                let n = p.len();
                let sum: u16 = p[..n - 2].iter().fold(0u16, |s, b| s.wrapping_add(*b as u16));
                p[n - 2] = sum as u8; p[n - 1] = (sum >> 8) as u8;
                self.raw(&p);
            }
            F::Pny => for i in 0..3u8 { let k = at(i as usize); self.wb(0x02, &[0x06, 0xFF, i, 0x00, k[0], k[1], k[2]]); },
            F::ZotacTuring => {
                self.raw(&[0xA0, 0x00, 0x00, c0[0], c0[1], c0[2], 0x00, 0x00]);
                let _ = self.bus.raw_read(self.addr, 32); // OpenRGB: the controller can hang without this read-back
            }
            F::ZotacV2 => {
                let zone = (self.zones[0] + self.zones[1]) as u8; // OpenRGB's "synchronized" zone index
                self.zotac_v2(true, 0, 0, 0, [0, 0, 0], 0);
                self.zotac_v2(true, 0, zone, 1, c0, 100);
                self.zotac_v2(true, 1, zone, 1, c0, 100);
            }
            F::ZotacBw => for z in 0..self.info.zones.len() {
                let k = at(z);
                let regs = [0x00, z as u8, 0x01, k[0], k[1], k[2], 0, 0, 0, 100, 0, 0, 0, 0, 0, 0];
                for (i, v) in regs.iter().enumerate() { self.w(0x20 + i as u8, *v); sleep_ms(3); }
                self.w(0x17, 0x01); sleep_ms(10);
            },
            F::Galax => { self.w(0x02, c0[0]); self.w(0x03, c0[1]); self.w(0x04, c0[2]); }
            F::SapphireV1 => { self.w(0x03, c0[0]); self.w(0x04, c0[1]); self.w(0x05, c0[2]); }
            F::SapphireV3 => { self.w(0x1A, c0[0]); self.w(0x1B, c0[1]); self.w(0x1C, c0[2]); }
            F::RedDevilV1 => self.wb(0x0E, &c0),
            F::RedDevilV2 => {
                if (0..24).all(|i| at(i) == c0) { self.wb(0x30, &c0); self.wb(0x31, &c0); }
                else { for i in 0..24 { if self.last.get(i) != Some(&at(i)) { self.wb(0x10 + i as u8, &at(i)); } } }
            }
            F::FusionBw(l) => {
                let ui = fusion_bw_zones(l);
                let hw_zones = [1, 6, 3, 5, 6, 6][l.min(5) as usize];
                let master = l == 4 || l == 5;
                let (ty, mode) = if l == 5 { (0x12, 0x01) } else { (0x16, 0x00) }; // 5090 D Ice: Direct is sent as Static
                // Like OpenRGB, the colour count carries over from one zone to the next within an update.
                let (mut n, mut cols) = (0usize, [[0u8; 3]; 8]);
                for hw in 0..hw_zones {
                    let u = match l { 3 if hw == 0 => continue, 3 => hw - 1, 4 | 5 if hw == 5 => 4, _ => hw };
                    if u >= ui.len() { cols[0] = c.last().copied().unwrap_or([0, 0, 0]); } else {
                        let start: usize = ui[..u].iter().map(|z| z.2).sum();
                        let cnt = ui[u].2;
                        for i in 0..cnt { cols[i] = at(start + i); }
                        if cols[..cnt].iter().any(|x| *x != cols[0]) { n = cnt; }
                    }
                    if n == 0 { self.bw[hw] = cols[0]; }
                    let k = self.bw[hw];
                    let mut p = [0u8; 64];
                    p[..11].copy_from_slice(&[ty, 0x01, mode, 0x00, 0x0A, k[0], k[1], k[2], 0x00, hw as u8, n as u8]);
                    let mut pos = if master { 11 } else { 12 };
                    for x in &cols[..n] { p[pos..pos + 3].copy_from_slice(x); pos += 3; }
                    self.raw(&p);
                }
            }
            F::PalitV1 => { self.w(0x03, c0[0]); self.w(0x04, c0[1]); self.w(0x05, c0[2]); self.w(0x06, 0xFF); }
            F::EvgaV1 => { self.w(0x09, c0[0]); self.w(0x0A, c0[1]); self.w(0x0B, c0[2]); }
            F::EvgaGp102 => for (i, z) in self.zones.iter().enumerate() {
                let (_, a, regs, ready, _) = GP102_ZONES[*z];
                let k = at(i);
                self.bus.write_reg(a, 0x0E, 0xE5); self.bus.write_reg(a, 0x0E, 0xE9);
                if self.bus.read_reg(a, 0x0E) != Some(ready) { continue; }
                for ch in 0..3 { self.bus.write_reg(a, regs[ch], k[ch]); }
                self.bus.write_reg(a, 0x0E, 0xE0);
                let _ = self.bus.read_reg(a, 0x0E); // the "done" status; OpenRGB only logs it
            },
            F::PnyEpicX(large) => for (i, (reg, led)) in pny_epicx_leds(large).into_iter().enumerate() {
                let k = at(i); self.wb(reg, &[0x09, 0xFF, led, 0x00, k[0], k[1], k[2]]);
            },
            F::ColorfulTuring => {
                let mut p = [0x08, 0x00, 0x20, 0x10, c0[0], c0[1], c0[2], 0x00];
                let sum = p.iter().fold(1u32, |s, b| s + *b as u32) & 0xFF;
                p[7] = (256 - sum) as u8;
                self.raw(&p);
            }
            F::Manli => {
                let mut p = [0u8; 30];
                p[0] = 0x01; p[7] = c0[0]; p[8] = c0[1]; p[9] = c0[2]; p[11] = 100;
                self.wb(0xA0, &p);
            }
        }
    }
}

impl Device for Gpu {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.init(); self.last.clear(); }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if !self.ready { self.init(); }
        if self.last.as_slice() == colors { return; }
        self.send(colors);
        self.last = colors.to_vec();
    }
}

pub fn detect(_ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for (ids, bus, where_) in gpus() {
        let (v, d, sv, sd) = ids;
        let mut tried = std::collections::HashSet::new();
        for &(cv, cd, csv, csd, addr, f, name) in CARDS {
            if (cv, cd, csv, csd) != (v, d, sv, sd) { continue; }
            if v == 0x1002 && sv == 0x1462 && amd::handles(sd) { continue; } // tested MSI Radeon driver has it
            if !tried.insert(addr) { continue; }
            let Some(zones) = probe(bus.as_ref(), addr, f, sd) else {
                out.push(Detected::Err(format!("{name}: RGB controller did not answer on I2C 0x{addr:02X}")));
                continue;
            };
            let zl: Vec<Zone> = match f {
                F::Fusion2 => (1..=5).map(|i| Zone::fixed(&format!("GPU zone {i}"), 0, 1)).collect(),
                F::EvgaV3 => zones.iter().map(|z| Zone::fixed(["Front logo", "End plate logo", "Back logo", "Addressable header"][*z], 0, 1)).collect(),
                F::Pny => vec![Zone::fixed("GPU", 1, 3)],
                F::ZotacBw => zotac_bw_zones(d, sd).into_iter().map(|n| Zone::fixed(n, 0, 1)).collect(),
                F::RedDevilV2 => vec![Zone::fixed("Stripe 1", 1, 3), Zone::fixed("Stripe 2", 1, 3), Zone::fixed("Hellstone", 1, 14), Zone::fixed("Devil", 1, 4)],
                F::FusionBw(l) => fusion_bw_zones(l).into_iter().map(|(n, k, c)| Zone::fixed(n, k, c)).collect(),
                F::EvgaGp102 => zones.iter().map(|z| Zone::fixed(GP102_ZONES[*z].0, 0, 1)).collect(),
                F::PnyEpicX(large) => {
                    let mut v = vec![Zone::fixed(if large { "Side Logo" } else { "Logo" }, 1, 4), Zone::fixed("Front", 1, 20), Zone::fixed("Arrow", 1, if large { 19 } else { 17 })];
                    if large { v.push(Zone::fixed("Rear Logo", 0, 1)); }
                    v
                }
                _ => vec![Zone::fixed("GPU", 0, 1)],
            };
            let vendor = name.split_whitespace().next().unwrap_or("GPU").to_string();
            // MSI v2 needs ~20 ms after every register write; the others are a handful of short writes, except the
            // ones below that pause between transfers or that the card stores on every change.
            let frame = match f {
                F::MsiV2 => 160,
                F::Fusion2 | F::EvgaV2 | F::Palit | F::FusionBw(0..=4) | F::EvgaGp102 | F::ZotacTuring => 60,
                F::FusionBw(_) => 120, // its static register takes at most 9 updates a second
                F::PnyEpicX(_) => 80,
                F::RedDevilV1 => 100,
                F::ZotacBw => 80 * zl.len() as u64,
                F::RedDevilV2 => 300,
                F::ZotacV2 | F::Manli => 450,
                _ => 40,
            };
            // Static-only cards that keep (save) every colour they are sent: only send settled colours.
            let slow = matches!(f, F::ZotacV2 | F::ZotacBw | F::Manli | F::RedDevilV1 | F::RedDevilV2);
            let version = if f == F::ZotacBw { bus.read_at(addr, 0xF0, 32).map(|b| zotac_bw_version(&b)).unwrap_or_default() } else { String::new() };
            let location = if f == F::EvgaGp102 {
                format!("I2C: {where_}, address {}", zones.iter().map(|z| format!("0x{:02X}", GP102_ZONES[*z].1)).collect::<Vec<_>>().join(", "))
            } else { format!("I2C: {where_}, address 0x{addr:02X}") };
            let note = if slow { "; the card stores each colour, so it only follows settled lighting" } else { "" };
            out.push(Detected::Ok(Box::new(Gpu {
                bus: bus.clone(), addr, f, sdev: sd, zones, last: vec![], ready: false, bw: [[0, 0, 0]; 6],
                info: Info {
                    name: name.into(), vendor, kind: "GPU".into(),
                    description: format!("{f:?} GPU RGB controller over the display driver's I2C (untested{note})"),
                    location, version,
                    zones: zl, modes: vec![Mode::direct(0)], min_frame_ms: frame, slow_direct: slow, ..Default::default()
                },
            })));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_has_no_bad_rows() {
        assert!(CARDS.len() > 500);
        assert!(CARDS.iter().all(|c| c.4 < 0x80 && !c.6.is_empty()));
        assert!(CARDS.iter().any(|c| c.5 == F::ZotacV2) && CARDS.iter().any(|c| c.5 == F::SapphireV1) && CARDS.iter().any(|c| c.5 == F::FusionBw(5)));
    }
    #[test]
    fn layouts_match_openrgb() {
        let leds = |l| fusion_bw_zones(l).iter().map(|z| z.2).sum::<usize>();
        assert_eq!((0..6).map(leds).collect::<Vec<_>>(), [1, 4, 2, 4, 26, 5]);
        assert_eq!(pny_epicx_leds(false).len(), 41);
        assert_eq!(pny_epicx_leds(true).len(), 44);
        assert_eq!(pny_epicx_leds(false)[0], (0x04, 20));
        assert_eq!(zotac_bw_version(b"N762E-1001\xFF\xFF  \0rest"), "N762E-1001");
        assert_eq!(zotac_bw_version(&[0xFF; 32]), "Unknown");
        assert_eq!(cstr(b"N612E-1011\0\0\0"), "N612E-1011");
    }

    /// Records every write; every read fails. Nothing touches real hardware.
    #[derive(Default)]
    struct Log(std::sync::Mutex<Vec<(u8, Vec<u8>)>>);
    impl Bus for Log {
        fn raw_write(&self, addr: u8, data: &[u8]) -> bool { self.0.lock().unwrap().push((addr, data.to_vec())); true }
        fn raw_read(&self, _: u8, _: usize) -> Option<Vec<u8>> { None }
        fn read_at(&self, _: u8, _: u8, _: usize) -> Option<Vec<u8>> { None }
    }
    fn sent(f: F, addr: u8, data: Vec<usize>, zones: Vec<Zone>, colors: &[Rgb]) -> Vec<(u8, Vec<u8>)> {
        let log = Arc::new(Log::default());
        let mut g = Gpu { bus: log.clone(), addr, f, sdev: 0, zones: data, last: vec![], ready: true, bw: [[0, 0, 0]; 6], info: Info { zones, ..Default::default() } };
        g.send(colors);
        let v = log.0.lock().unwrap().clone();
        v
    }
    #[test]
    fn packets_match_openrgb() {
        // Colorful Turing: checksum = 256 - (1 + sum of the first seven bytes).
        assert_eq!(sent(F::ColorfulTuring, 0x50, vec![1], vec![], &[[10, 20, 30]]), [(0x50, vec![0x08, 0x00, 0x20, 0x10, 10, 20, 30, 0x8B])]);
        // Zotac v2 with two zones and no strip header: on, then idle and active configs for synchronized zone 2.
        let z = sent(F::ZotacV2, 0x49, vec![2, 0], vec![], &[[1, 2, 3]]);
        assert_eq!(z.len(), 3);
        assert!(z.iter().all(|p| p.1.len() == 21 && p.1[0] == 0xA0 && p.1[1] == 1));
        assert_eq!(&z[1].1[5..16], &[0, 2, 0, 1, 2, 3, 0, 100, 0, 0, 1]);
        assert_eq!(z[2].1[5], 1);
        // Fusion 2 Blackwell AORUS Master 5080: six hardware zones, colour list from byte 11 once a fan differs.
        let zl: Vec<Zone> = fusion_bw_zones(4).into_iter().map(|(n, k, c)| Zone::fixed(n, k, c)).collect();
        let mut cols = vec![[9, 9, 9]; 26];
        let p = sent(F::FusionBw(4), 0x75, vec![1], zl.clone(), &cols);
        assert_eq!(p.len(), 6);
        assert_eq!(&p[0].1[..11], &[0x16, 0x01, 0x00, 0x00, 0x0A, 9, 9, 9, 0x00, 0x00, 0x00]);
        assert!(p.iter().all(|x| x.1.len() == 64));
        cols[1] = [1, 2, 3];
        let p = sent(F::FusionBw(4), 0x75, vec![1], zl, &cols);
        assert_eq!(&p[0].1[5..14], &[0, 0, 0, 0x00, 0x00, 8, 9, 9, 9]);
        assert_eq!(&p[0].1[14..17], &[1, 2, 3]);
        // 5090 D Ice sends Direct as Static on the mode register.
        assert_eq!(&sent(F::FusionBw(5), 0x75, vec![1], vec![], &[[0, 0, 0]])[0].1[..3], &[0x12, 0x01, 0x01]);
        // PNY Epic-X small: one block write per LED, logo LEDs first at index 20.
        let p = sent(F::PnyEpicX(false), 0x60, vec![1], vec![], &[[4, 5, 6]; 41]);
        assert_eq!(p.len(), 41);
        assert_eq!(p[0], (0x60, vec![0x04, 0x09, 0xFF, 20, 0x00, 4, 5, 6]));
        assert_eq!(p[40].1[..4], [0x02, 0x09, 0xFF, 16]);
    }
    /// Lists this PC's GPUs and which table rows match. Reads PCI IDs only, sends nothing to the card.
    #[test]
    #[ignore]
    fn list_local_gpus() {
        for (ids, _, w) in gpus() {
            let m: Vec<_> = CARDS.iter().filter(|c| (c.0, c.1, c.2, c.3) == ids).map(|c| (c.6, c.4, c.5)).collect();
            println!("{w}: {:04X}:{:04X} sub {:04X}:{:04X} -> {m:?} (msi_gpu_amd has it: {})", ids.0, ids.1, ids.2, ids.3, ids.0 == 0x1002 && ids.2 == 0x1462 && amd::handles(ids.3));
        }
    }
}
