//! Graphics card RGB over the display driver's I2C bus: NVIDIA through NVAPI (nvapi64.dll) and AMD through ADL
//! (atiadlxx.dll). Cards are matched by their exact PCI vendor / device / subsystem IDs from OpenRGB's detector
//! list, and each controller is checked with the same harmless probe OpenRGB uses before it is listed.
//! Families: MSI (v1, v2), ASUS Aura, Gigabyte RGB Fusion and Fusion 2, EVGA (Turing, Ampere), Palit / Gainward,
//! Colorful and PNY. All untested on real hardware here; MSI Radeon cards stay on the tested msi_gpu_amd driver.

use super::msi_gpu_amd::{self as amd, AdapterInfoX2, AdlI2c};
use super::Ctx;
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use libloading::Library;
use std::ffi::c_void;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Debug)]
enum F { MsiV1, MsiV2, Aura, Fusion, Fusion2, EvgaV2, EvgaV3, Palit, Colorful, Pny }

include!("gpu_cards.rs");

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

/// OpenRGB's presence check for each family. Only reads, except Fusion / Fusion 2 / Colorful, whose check is a
/// documented "who are you" request that does not change the lights.
fn probe(bus: &dyn Bus, addr: u8, f: F, sdev: u16) -> Option<Vec<usize>> {
    let one = Some(vec![1]);
    match f {
        F::MsiV1 | F::MsiV2 => bus.read_reg(addr, 0x22).and(one),
        F::EvgaV2 => bus.read_reg(addr, 0x60).and(one),
        F::Pny => bus.read_reg(addr, 0x02).and(Some(vec![3])),
        F::Aura => (bus.read_reg(addr, 0x20)? == 0x15 && bus.read_reg(addr, 0x21)? == 0x89).then(|| vec![1]),
        F::Palit => ((0..5).all(|i| bus.read_reg(addr, 0x07 + i) == Some(b"PALIT"[i as usize]))).then(|| vec![1]),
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

struct Gpu { bus: Arc<dyn Bus>, addr: u8, f: F, sdev: u16, zones: Vec<usize>, info: Info, last: Vec<Rgb>, ready: bool }

impl Gpu {
    fn w(&self, reg: u8, val: u8) { self.bus.write_reg(self.addr, reg, val); if matches!(self.f, F::MsiV2) { sleep_ms(20); } }
    fn wb(&self, reg: u8, data: &[u8]) { self.bus.write_block(self.addr, reg, data); }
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
            _ => {}
        }
        self.ready = true;
    }
    fn send(&self, c: &[Rgb]) {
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
                _ => vec![Zone::fixed("GPU", 0, 1)],
            };
            let vendor = name.split_whitespace().next().unwrap_or("GPU").to_string();
            // MSI v2 needs ~20 ms after every register write; the others are a handful of short writes.
            let frame = match f { F::MsiV2 => 160, F::Fusion2 | F::EvgaV2 | F::Palit => 60, _ => 40 };
            out.push(Detected::Ok(Box::new(Gpu {
                bus: bus.clone(), addr, f, sdev: sd, zones, last: vec![], ready: false,
                info: Info {
                    name: name.into(), vendor, kind: "GPU".into(),
                    description: format!("{f:?} GPU RGB controller over the display driver's I2C (untested)"),
                    location: format!("I2C: {where_}, address 0x{addr:02X}"),
                    zones: zl, modes: vec![Mode::direct(0)], min_frame_ms: frame, ..Default::default()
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
