//! MSI Radeon "Gaming X/Z Trio" GPUs: RGB MCU at I2C address 0x68, reached through
//! the AMD display driver's I2C interface (ADL, atiadlxx.dll). No extra drivers needed.

use super::Ctx;
use crate::device::{color_mode, flag, Detected, Device, HwOpts, Info, Mode, Rgb, Zone};
use libloading::Library;
use std::ffi::c_void;
use std::sync::OnceLock;

const ADDR: i32 = 0x68;
const R_MODE: u8 = 0x22;
const R_UNKNOWN: u8 = 0x26;
const R1: u8 = 0x30;
const R2: u8 = 0x27;
const R3: u8 = 0x2A;
const R_BRIGHT: u8 = 0x36;
const R_SPEED: u8 = 0x38;
const BRIGHT_MULT: i32 = 20;
const SPEEDS: [u8; 3] = [0x04, 0x02, 0x01];

const CARDS: &[(u16, &str)] = &[
    (0x3951, "MSI Radeon RX 6800 XT Gaming X Trio"), (0x3953, "MSI Radeon RX 6800 XT Gaming Z Trio"), (0x3961, "MSI Radeon RX 6800 Gaming X Trio"),
    (0x3956, "MSI Radeon RX 6800 Gaming Z Trio"), (0x3952, "MSI Radeon RX 6900 XT Gaming X Trio"), (0x3955, "MSI Radeon RX 6950 XT Gaming X Trio"),
    (0x3981, "MSI Radeon RX 6700 XT Gaming X"), (0x3990, "MSI Radeon RX 6750 XT Gaming X Trio"), (0x5020, "MSI Radeon RX 6600 XT Gaming X"),
    (0x5026, "MSI Radeon RX 6650 XT Gaming X"), (0xC810, "MSI Radeon RX 5600 XT Gaming X"), (0x5200, "MSI Radeon RX 7900 XTX Gaming X Trio"),
    (0x5201, "MSI Radeon RX 7900 XT Gaming Trio Classic"),
];

const HW_MODES: &[(&str, i32, i32)] = &[
    ("Off", 0x01, 0), ("Static", 0x13, 1), ("Rainbow", 0x08, 0), ("Raindrop", 0x1A, 1), ("Magic", 0x07, 1), ("Patrolling", 0x05, 1),
    ("Streaming", 0x06, 1), ("Lightning", 0x15, 1), ("Wave", 0x1F, 1), ("Meteor", 0x16, 1), ("Stack", 0x0D, 1), ("Rhythm", 0x0B, 1),
    ("Flowing", 0x09, 1), ("Whirling", 0x0F, 1), ("Twisting", 0x11, 1), ("Laminating", 0x1D, 1), ("Fade In", 0x14, 2),
    ("Breathing", 0x04, 1), ("Flashing", 0x02, 1), ("Double Flashing", 0x03, 1),
];

#[repr(C)]
struct AdlI2c { size: i32, line: i32, address: i32, offset: i32, action: i32, speed: i32, data_size: i32, data: *mut u8 }

#[repr(C)]
struct AdapterInfoX2 {
    size: i32, adapter_index: i32, udid: [u8; 256], bus: i32, device: i32, function: i32, vendor: i32,
    adapter_name: [u8; 256], display_name: [u8; 256], present: i32, exist: i32, driver_path: [u8; 256], driver_path_ext: [u8; 256],
    pnp: [u8; 256], os_display_index: i32, info_mask: i32, info_value: i32,
}

type MallocCb = unsafe extern "system" fn(i32) -> *mut c_void;
type CreateFn = unsafe extern "C" fn(MallocCb, i32, *mut *mut c_void) -> i32;
type InfoX4Fn = unsafe extern "C" fn(*mut c_void, i32, *mut i32, *mut *mut AdapterInfoX2) -> i32;
type I2cFn = unsafe extern "C" fn(*mut c_void, i32, *mut AdlI2c) -> i32;

extern "C" { fn malloc(size: usize) -> *mut c_void; }
unsafe extern "system" fn adl_malloc(size: i32) -> *mut c_void { malloc(size.max(0) as usize) }

struct Adl { _lib: Library, ctx: usize, info: InfoX4Fn, i2c: I2cFn }
unsafe impl Send for Adl {}
unsafe impl Sync for Adl {}

fn adl() -> Option<&'static Adl> {
    static ADL: OnceLock<Option<Adl>> = OnceLock::new();
    ADL.get_or_init(|| unsafe {
        let lib = Library::new("atiadlxx.dll").ok()?;
        let create: CreateFn = *lib.get::<CreateFn>(b"ADL2_Main_Control_Create\0").ok()?;
        let info: InfoX4Fn = *lib.get::<InfoX4Fn>(b"ADL2_Adapter_AdapterInfoX4_Get\0").ok()?;
        let i2c: I2cFn = *lib.get::<I2cFn>(b"ADL2_Display_WriteAndReadI2C\0").ok()?;
        let mut ctx: *mut c_void = std::ptr::null_mut();
        if create(adl_malloc, 1, &mut ctx) != 0 { return None; }
        Some(Adl { _lib: lib, ctx: ctx as usize, info, i2c })
    }).as_ref()
}

/// The card shows one colour on all its LEDs, and its firmware fades a little each time it gets a new colour, so a
/// fast stream of colours looks stepped. Colours are eased towards each new frame (about 0.4 s to settle), and the
/// Devices page update rate sets how often a colour is written, so the card's own fades can join up.
const EASE_SECS: f32 = 0.4;

struct MsiGpu { adl: &'static Adl, adapter: i32, info: Info, direct: bool, last: Option<Rgb>, target: Option<Rgb>, cur: [f32; 3], at: std::time::Instant, every: std::time::Duration, wrote: std::time::Instant }

impl MsiGpu {
    fn xfer(&self, action: i32, offset: u8, data: &mut [u8]) -> bool {
        let mut req = AdlI2c { size: std::mem::size_of::<AdlI2c>() as i32, line: 1, address: ADDR << 1, offset: offset as i32, action, speed: 100, data_size: data.len() as i32, data: data.as_mut_ptr() };
        unsafe { (self.adl.i2c)(self.adl.ctx as *mut c_void, self.adapter, &mut req) == 0 }
    }
    fn read(&self, reg: u8) -> i32 { let mut b = [0u8]; if self.xfer(1, reg, &mut b) { b[0] as i32 } else { -1 } }
    fn write(&self, reg: u8, val: u8) { let mut b = [reg, val]; self.xfer(2, 0, &mut b); }
    fn rgb(&self, base: u8, c: Rgb) { self.write(base, c[0]); self.write(base + 1, c[1]); self.write(base + 2, c[2]); }
    fn step(&mut self) {
        let Some(t) = self.target else { return };
        let dt = self.at.elapsed().as_secs_f32().min(0.5);
        self.at = std::time::Instant::now();
        let a = 1.0 - (-dt / EASE_SECS * 3.0).exp();
        for ch in 0..3 {
            let goal = t[ch] as f32;
            self.cur[ch] += (goal - self.cur[ch]) * a;
            if (goal - self.cur[ch]).abs() < 1.0 { self.cur[ch] = goal; }
        }
        let c = [self.cur[0].round() as u8, self.cur[1].round() as u8, self.cur[2].round() as u8];
        if self.last == Some(c) || self.wrote.elapsed() < self.every { return; }
        self.wrote = std::time::Instant::now();
        self.write(R_UNKNOWN, 0);
        self.rgb(R1, c);
        self.last = Some(c);
    }
}

impl Device for MsiGpu {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.write(R_BRIGHT, (5 * BRIGHT_MULT) as u8); self.write(R_MODE, 0x13); self.direct = true; self.last = None; self.target = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if !self.direct { self.set_direct(); }
        let c = colors.first().copied().unwrap_or([0, 0, 0]);
        if self.target.is_none() { self.cur = [c[0] as f32, c[1] as f32, c[2] as f32]; self.at = std::time::Instant::now(); }
        if self.target != Some(c) { self.target = Some(c); }
        self.step();
    }
    fn easing(&self) -> bool { self.direct && self.target.map(|t| self.last != Some(t) || (0..3).any(|ch| self.cur[ch] != t[ch] as f32)).unwrap_or(false) }
    fn tick(&mut self) { self.step(); }
    fn set_rate(&mut self, fps: f64) { self.every = std::time::Duration::from_millis(if fps > 0.0 { (1000.0 / fps) as u64 } else { 33 }); }
    fn set_hardware_mode(&mut self, m: &Mode, opts: &HwOpts) {
        self.direct = false; self.target = None;
        let cols = opts.colors.clone().filter(|c| !c.is_empty()).unwrap_or_else(|| m.colors.clone());
        if m.color_mode == color_mode::SPECIFIC && !cols.is_empty() {
            self.write(R_UNKNOWN, 0);
            if m.value == 0x14 { self.rgb(R2, cols[0]); self.rgb(R3, *cols.get(1).unwrap_or(&cols[0])); } else { self.rgb(R1, cols[0]); }
        }
        if m.flags & flag::BRIGHTNESS != 0 { self.write(R_BRIGHT, (opts.brightness.unwrap_or(m.brightness).clamp(0, 5) * BRIGHT_MULT) as u8); }
        if m.flags & flag::SPEED != 0 { self.write(R_SPEED, SPEEDS[opts.speed.unwrap_or(m.speed).clamp(0, 2) as usize]); }
        self.write(R_MODE, m.value as u8);
    }
}

fn cstr(b: &[u8]) -> String { String::from_utf8_lossy(&b[..b.iter().position(|x| *x == 0).unwrap_or(b.len())]).into_owned() }

pub fn detect(_ctx: &Ctx) -> Vec<Detected> {
    let Some(adl) = adl() else { return vec![] }; // no AMD driver installed
    let (mut num, mut list) = (0i32, std::ptr::null_mut::<AdapterInfoX2>());
    if unsafe { (adl.info)(adl.ctx as *mut c_void, -1, &mut num, &mut list) } != 0 || num <= 0 || list.is_null() { return vec![]; }
    let adapters = unsafe { std::slice::from_raw_parts(list, num as usize) };
    let mut out = vec![];
    let mut buses = std::collections::HashSet::new();
    for a in adapters {
        if !buses.insert(a.bus) { continue; }
        let pnp = cstr(&a.pnp).to_uppercase();
        let (Some(v), Some(s)) = (pnp.find("VEN_"), pnp.find("SUBSYS_")) else { continue };
        if &pnp[v + 4..v + 8] != "1002" || pnp.len() < s + 15 || &pnp[s + 11..s + 15] != "1462" { continue; }
        let sub = u16::from_str_radix(&pnp[s + 7..s + 11], 16).unwrap_or(0);
        let Some((_, name)) = CARDS.iter().find(|c| c.0 == sub) else { continue };
        let bright = |m: Mode| Mode { brightness_min: 0, brightness_max: 5, brightness: 5, ..m };
        let mut modes = vec![bright(Mode::direct(0x13))];
        for (n, v, c) in HW_MODES {
            let mut m = Mode::new(n, *v);
            m.flags = if *v != 0x01 { flag::BRIGHTNESS } else { 0 } | if *v != 0x01 && *v != 0x13 { flag::SPEED } else { 0 } | if *c > 0 { flag::SPECIFIC } else { 0 };
            m.speed_min = 0; m.speed_max = 2; m.speed = 1;
            if *v != 0x01 { m = bright(m); }
            if *c > 0 { m.color_mode = color_mode::SPECIFIC; m.colors_min = *c; m.colors_max = *c; m.colors = if *c == 2 { vec![[255, 0, 0], [0, 0, 255]] } else { vec![[255, 0, 0]] }; }
            modes.push(m);
        }
        let g = MsiGpu {
            adl, adapter: a.adapter_index, direct: false, last: None, target: None, cur: [0.0; 3], at: std::time::Instant::now(), every: std::time::Duration::from_millis(33), wrote: std::time::Instant::now(),
            info: Info {
                name: (*name).into(), vendor: "MSI".into(), kind: "GPU".into(), description: "MSI GPU RGB controller over AMD ADL I2C".into(),
                location: format!("I2C: AMD ADL adapter {}, address 0x68", a.adapter_index),
                zones: vec![Zone::fixed("GPU", 0, 1)], modes,
                // In static mode this controller refreshes its LEDs only in bursts, seconds apart, so animated
                // software effects use the matching built-in animation (hw_assist).
                min_frame_ms: 33, hw_assist: true, ..Default::default()
            },
        };
        if g.read(R_MODE) < 0 { out.push(Detected::Err(format!("{name}: RGB controller did not answer on I2C 0x68"))); continue; }
        out.push(Detected::Ok(Box::new(g)));
    }
    out
}
