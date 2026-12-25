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
pub(super) struct AdlI2c { pub(super) size: i32, pub(super) line: i32, pub(super) address: i32, pub(super) offset: i32, pub(super) action: i32, pub(super) speed: i32, pub(super) data_size: i32, pub(super) data: *mut u8 }

#[repr(C)]
pub(super) struct AdapterInfoX2 {
    pub(super) size: i32, pub(super) adapter_index: i32, pub(super) udid: [u8; 256], pub(super) bus: i32, pub(super) device: i32, pub(super) function: i32, pub(super) vendor: i32,
    pub(super) adapter_name: [u8; 256], pub(super) display_name: [u8; 256], pub(super) present: i32, pub(super) exist: i32, pub(super) driver_path: [u8; 256], pub(super) driver_path_ext: [u8; 256],
    pub(super) pnp: [u8; 256], pub(super) os_display_index: i32, pub(super) info_mask: i32, pub(super) info_value: i32,
}

type MallocCb = unsafe extern "system" fn(i32) -> *mut c_void;
type CreateFn = unsafe extern "C" fn(MallocCb, i32, *mut *mut c_void) -> i32;
pub(super) type InfoX4Fn = unsafe extern "C" fn(*mut c_void, i32, *mut i32, *mut *mut AdapterInfoX2) -> i32;
pub(super) type I2cFn = unsafe extern "C" fn(*mut c_void, i32, *mut AdlI2c) -> i32;

extern "C" { fn malloc(size: usize) -> *mut c_void; }
unsafe extern "system" fn adl_malloc(size: i32) -> *mut c_void { malloc(size.max(0) as usize) }

pub(super) struct Adl { _lib: Library, pub(super) ctx: usize, pub(super) info: InfoX4Fn, pub(super) i2c: I2cFn }
unsafe impl Send for Adl {}
unsafe impl Sync for Adl {}

pub(super) fn adl() -> Option<&'static Adl> {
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

/// The card shows one colour on all its LEDs. Hardware tests on an RX 6800 XT Gaming X Trio: colour writes show
/// instantly, but a stream of small steps never looks smooth (the card's colour resolution is coarse), while its own
/// Fade In mode is perfectly smooth. So animated effects use the built-in modes (engine hw_assist) and the streamed
/// colours here are only eased a little. A single 3-byte block write at 0x30 was unreliable and is not used.
const EASE_SECS: f32 = 0.12;

struct MsiGpu { adl: &'static Adl, adapter: i32, info: Info, direct: bool, last: Option<Rgb>, target: Option<Rgb>, cur: [f32; 3], at: std::time::Instant, every: std::time::Duration, wrote: std::time::Instant }

impl MsiGpu {
    fn xfer(&self, action: i32, offset: u8, data: &mut [u8]) -> bool {
        let mut req = AdlI2c { size: std::mem::size_of::<AdlI2c>() as i32, line: 1, address: ADDR << 1, offset: offset as i32, action, speed: 100, data_size: data.len() as i32, data: data.as_mut_ptr() };
        unsafe { (self.adl.i2c)(self.adl.ctx as *mut c_void, self.adapter, &mut req) == 0 }
    }
    fn read(&self, reg: u8) -> i32 { let mut b = [0u8]; if self.xfer(1, reg, &mut b) { b[0] as i32 } else { -1 } }
    fn write(&self, reg: u8, val: u8) { let mut b = [reg, val]; self.xfer(2, 0, &mut b); }
    fn rgb(&self, base: u8, c: Rgb) { self.write(base, c[0]); self.write(base + 1, c[1]); self.write(base + 2, c[2]); }
    /// R, G and B in one I2C transaction (registers base, base+1, base+2).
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
    fn set_direct(&mut self) {
        crate::applog::log("GPU: direct colours"); self.write(R_UNKNOWN, 0); self.write(R_BRIGHT, (5 * BRIGHT_MULT) as u8); self.write(R_MODE, 0x13); self.direct = true; self.last = None; self.target = None; }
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
        crate::applog::log(&format!("GPU: built-in {} colours {:?} speed {:?} brightness {:?}", m.name, opts.colors, opts.speed, opts.brightness));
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

pub(super) fn cstr(b: &[u8]) -> String { String::from_utf8_lossy(&b[..b.iter().position(|x| *x == 0).unwrap_or(b.len())]).into_owned() }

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
                // Effects with a matching built-in animation (breathing, rainbow, strobe ...) use it (hw_assist).
                min_frame_ms: 33, hw_assist: true, ..Default::default()
            },
        };
        if g.read(R_MODE) < 0 { out.push(Detected::Err(format!("{name}: RGB controller did not answer on I2C 0x68"))); continue; }
        out.push(Detected::Ok(Box::new(g)));
    }
    out
}

/// Manual test on real hardware, watched by a person: `cargo test --release -- --ignored gpu_lab --nocapture`.
/// Each test starts with N blinks (N = test number), then about 10 s of a slow red → blue → green → red fade.
#[cfg(test)]
mod lab {
    use super::*;
    use std::time::{Duration, Instant};

    pub fn gpu() -> MsiGpu {
        let adl = adl().expect("ADL");
        let (mut num, mut list) = (0i32, std::ptr::null_mut::<AdapterInfoX2>());
        unsafe { (adl.info)(adl.ctx as *mut c_void, -1, &mut num, &mut list) };
        let adapters = unsafe { std::slice::from_raw_parts(list, num as usize) };
        let a = adapters.iter().find(|a| { let p = cstr(&a.pnp).to_uppercase(); p.contains("VEN_1002") && p.contains("1462") }).expect("MSI AMD GPU");
        MsiGpu { adl, adapter: a.adapter_index, direct: false, last: None, target: None, cur: [0.0; 3], at: Instant::now(), every: Duration::from_millis(33), wrote: Instant::now(), info: Info::default() }
    }
    fn colour_at(t: f32) -> Rgb {
        let keys = [[255.0, 0.0, 0.0], [0.0, 0.0, 255.0], [0.0, 255.0, 0.0], [255.0, 0.0, 0.0]];
        let x = (t / 10.0).fract() * 3.0;
        let i = x.floor() as usize; let f = x - i as f32;
        let (a, b) = (keys[i], keys[i + 1]);
        [(a[0] + (b[0] - a[0]) * f) as u8, (a[1] + (b[1] - a[1]) * f) as u8, (a[2] + (b[2] - a[2]) * f) as u8]
    }
    fn blinks(g: &MsiGpu, n: usize) {
        g.write(R_BRIGHT, 100);
        for _ in 0..n {
            g.write(R_UNKNOWN, 0); g.rgb(R1, [255, 255, 255]); g.write(R_MODE, 0x13);
            std::thread::sleep(Duration::from_millis(350));
            g.write(R_MODE, 0x01);
            std::thread::sleep(Duration::from_millis(350));
        }
        std::thread::sleep(Duration::from_millis(1200));
    }
    fn stream(g: &MsiGpu, fps: u64, secs: f32, f: &dyn Fn(&MsiGpu, Rgb)) -> (u32, u32) {
        g.write(R_BRIGHT, 100); g.write(R_MODE, 0x13);
        let t0 = Instant::now(); let (mut n, mut bad) = (0u32, 0u32);
        while t0.elapsed().as_secs_f32() < secs {
            let c = colour_at(t0.elapsed().as_secs_f32());
            f(g, c);
            n += 1;
            if g.read(R1) != c[0] as i32 { bad += 1; }
            std::thread::sleep(Duration::from_millis(1000 / fps));
        }
        (n, bad)
    }

    #[test]
    #[ignore]
    fn gpu_lab() {
        let g = gpu();
        let log = |s: &str| println!("{:>8.1}s  {s}", 0.0);
        let _ = log;
        let start = Instant::now();
        let say = |s: String| println!("[{:5.1}s] {s}", start.elapsed().as_secs_f32());
        say(format!("mode register now: {:#04X}", g.read(R_MODE)));

        let tests: Vec<(&str, u64, Box<dyn Fn(&MsiGpu, Rgb)>)> = vec![
            ("1: static, 26=0 then R,G,B each frame, 30 fps (current way)", 30, Box::new(|g, c| { g.write(R_UNKNOWN, 0); g.rgb(R1, c); })),
            ("2: static, R,G,B only (no 26), 30 fps", 30, Box::new(|g, c| { g.rgb(R1, c); })),
            ("3: static, one 3-byte block write at 0x30, 30 fps", 30, Box::new(|g, c| { let mut b = [R1, c[0], c[1], c[2]]; g.xfer(2, 0, &mut b); })),
            ("4: static, colours then mode 13 again, 30 fps", 30, Box::new(|g, c| { g.write(R_UNKNOWN, 0); g.rgb(R1, c); g.write(R_MODE, 0x13); })),
            ("5: static, current way, 60 fps", 60, Box::new(|g, c| { g.write(R_UNKNOWN, 0); g.rgb(R1, c); })),
        ];
        for (i, (name, fps, f)) in tests.iter().enumerate() {
            blinks(&g, i + 1);
            say(format!("start {name}"));
            let t = Instant::now();
            let (n, bad) = stream(&g, *fps, 10.0, f.as_ref());
            say(format!("  {n} frames, {bad} read back different, {:.1} ms per frame", t.elapsed().as_secs_f64() * 1000.0 / n as f64));
        }
        // 6 and 7: the card's own two-colour fade, red ↔ blue
        for (i, speed) in [(6usize, 0x02u8), (7, 0x04)] {
            blinks(&g, i);
            say(format!("start {i}: built-in Fade In red/blue, speed {speed:#04X}"));
            g.write(R_UNKNOWN, 0); g.rgb(R2, [255, 0, 0]); g.rgb(R3, [0, 0, 255]); g.write(R_BRIGHT, 100); g.write(R_SPEED, speed); g.write(R_MODE, 0x14);
            std::thread::sleep(Duration::from_secs(10));
        }
        blinks(&g, 8);
        say("start 8: built-in Rainbow (for comparison), then left on".into());
        g.write(R_BRIGHT, 100); g.write(R_SPEED, 0x02); g.write(R_MODE, 0x08);
        say("done".into());
    }
}

#[cfg(test)]
fn lab_gpu() -> MsiGpu { lab::gpu() }

#[cfg(test)]
mod peek {
    #[test]
    #[ignore]
    fn gpu_peek() {
        let g = super::lab_gpu();
        for (n, r) in [("mode", 0x22u8), ("26", 0x26), ("R1", 0x30), ("G1", 0x31), ("B1", 0x32), ("bright", 0x36), ("speed", 0x38)] {
            println!("{n:>6} {r:#04X} = {}", g.read(r));
        }
    }
}

#[cfg(test)]
mod lab2 {
    use super::*;
    use std::time::{Duration, Instant};
    #[test]
    #[ignore]
    fn gpu_lab2() {
        let g = lab_gpu();
        let blink = |n: usize| { for _ in 0..n { g.write(R_UNKNOWN, 0); g.rgb(R1, [255, 255, 255]); g.write(R_MODE, 0x13); std::thread::sleep(Duration::from_millis(350)); g.write(R_MODE, 0x01); std::thread::sleep(Duration::from_millis(350)); } std::thread::sleep(Duration::from_millis(1200)); };
        let col = |t: f32| -> Rgb { let k = [[255.0f32, 0.0, 0.0], [0.0, 0.0, 255.0], [0.0, 255.0, 0.0], [255.0, 0.0, 0.0]]; let x = (t / 10.0).fract() * 3.0; let i = x.floor() as usize; let f = x - i as f32; let (a, b) = (k[i], k[i + 1]); [(a[0] + (b[0] - a[0]) * f) as u8, (a[1] + (b[1] - a[1]) * f) as u8, (a[2] + (b[2] - a[2]) * f) as u8] };
        for (n, read) in [(1usize, false), (2, true)] {
            blink(n);
            println!("test {n}: block write, read after = {read}");
            g.write(R_UNKNOWN, 0); g.write(R_BRIGHT, 100); g.write(R_MODE, 0x13);
            let t0 = Instant::now();
            while t0.elapsed().as_secs_f32() < 10.0 {
                let c = col(t0.elapsed().as_secs_f32());
                let mut b = [R1, c[0], c[1], c[2]]; g.xfer(2, 0, &mut b);
                if read { let _ = g.read(R1); }
                std::thread::sleep(Duration::from_millis(33));
            }
        }
        g.write(R_MODE, 0x08);
        println!("done");
    }
}

#[cfg(test)]
mod lab3 {
    use super::*;
    use std::time::{Duration, Instant};
    /// Separated by 5 s of the built-in rainbow. Each test holds red, then blue, then green for 4 s each,
    /// to see how fast and how smoothly the card moves to a new colour.
    #[test]
    #[ignore]
    fn gpu_lab3() {
        let g = lab_gpu();
        let start = Instant::now();
        let tests: [(&str, bool, u8); 3] = [("1: one write + read, speed fast (01)", true, 0x01), ("2: R,G,B separate writes, speed fast (01)", false, 0x01), ("3: one write + read, speed slow (04)", true, 0x04)];
        for (name, block, speed) in tests {
            g.write(R_SPEED, 0x02); g.write(R_MODE, 0x08);
            std::thread::sleep(Duration::from_secs(5));
            println!("[{:5.1}s] {name}", start.elapsed().as_secs_f32());
            g.write(R_UNKNOWN, 0); g.write(R_BRIGHT, 100); g.write(R_SPEED, speed); g.write(R_MODE, 0x13);
            for c in [[255u8, 0, 0], [0, 0, 255], [0, 255, 0]] {
                let t0 = Instant::now();
                while t0.elapsed() < Duration::from_secs(4) {
                    if block { let mut b = [R1, c[0], c[1], c[2]]; g.xfer(2, 0, &mut b); let _ = g.read(R1); } else { g.write(R_UNKNOWN, 0); g.rgb(R1, c); }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        g.write(R_SPEED, 0x02); g.write(R_MODE, 0x08);
        println!("done");
    }
}

#[cfg(test)]
mod lab4 {
    use super::*;
    use std::time::{Duration, Instant};
    #[test]
    #[ignore]
    fn gpu_lab4() {
        let g = lab_gpu();
        let start = Instant::now();
        let say = |s: &str| println!("[{:5.1}s] {s}", start.elapsed().as_secs_f32());
        let rainbow = || { g.write(R_SPEED, 0x02); g.write(R_MODE, 0x08); std::thread::sleep(Duration::from_secs(5)); };
        let stat = || { g.write(R_UNKNOWN, 0); g.write(R_BRIGHT, 100); g.write(R_MODE, 0x13); };
        let set = |c: Rgb| { g.write(R_UNKNOWN, 0); g.rgb(R1, c); };
        // 1: red/blue swap every 150 ms
        rainbow(); say("1: red/blue swap every 150 ms"); stat();
        let t0 = Instant::now(); let mut k = 0;
        while t0.elapsed() < Duration::from_secs(6) { set(if k % 2 == 0 { [255, 0, 0] } else { [0, 0, 255] }); k += 1; std::thread::sleep(Duration::from_millis(150)); }
        // 2: slow ramp red → blue over 8 s, 30 fps
        rainbow(); say("2: ramp red to blue over 8 s, 30 fps"); stat();
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(8) { let f = t0.elapsed().as_secs_f32() / 8.0; set([(255.0 * (1.0 - f)) as u8, 0, (255.0 * f) as u8]); std::thread::sleep(Duration::from_millis(33)); }
        std::thread::sleep(Duration::from_secs(2));
        // 3: built-in Fade In red/blue, set once
        rainbow(); say("3: built-in Fade In red/blue, set once");
        let fade = || { g.write(R_UNKNOWN, 0); g.rgb(R2, [255, 0, 0]); g.rgb(R3, [0, 0, 255]); g.write(R_BRIGHT, 100); g.write(R_SPEED, 0x02); g.write(R_MODE, 0x14); };
        fade(); std::thread::sleep(Duration::from_secs(10));
        // 4: same, but every setting re-sent each second (like the app re-applying a mode)
        rainbow(); say("4: built-in Fade In red/blue, re-sent every second");
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(10) { fade(); std::thread::sleep(Duration::from_secs(1)); }
        g.write(R_SPEED, 0x02); g.write(R_MODE, 0x08);
        say("done");
    }
}

#[cfg(test)]
mod lab5 {
    use super::*;
    use std::time::{Duration, Instant};
    /// Does the card have more than one colour slot it shows in static mode? Slot 1 is 0x30, slot 2 0x27, slot 3 0x2A.
    #[test]
    #[ignore]
    fn gpu_lab5() {
        let g = lab_gpu();
        let start = Instant::now();
        let say = |s: &str| println!("[{:5.1}s] {s}", start.elapsed().as_secs_f32());
        let rainbow = || { g.write(R_SPEED, 0x02); g.write(R_MODE, 0x08); std::thread::sleep(Duration::from_secs(4)); };
        let show = |a: Rgb, b: Rgb, c: Rgb| { g.write(R_UNKNOWN, 0); g.rgb(R1, a); g.rgb(R2, b); g.rgb(R3, c); g.write(R_BRIGHT, 100); g.write(R_MODE, 0x13); std::thread::sleep(Duration::from_secs(8)); };
        let (k, r, gr, b) = ([0u8, 0, 0], [255u8, 0, 0], [0u8, 255, 0], [0u8, 0, 255]);
        rainbow(); say("1: slot 1 red, others off"); show(r, k, k);
        rainbow(); say("2: slot 2 green, others off"); show(k, gr, k);
        rainbow(); say("3: slot 3 blue, others off"); show(k, k, b);
        rainbow(); say("4: slot 1 red, slot 2 green, slot 3 blue"); show(r, gr, b);
        g.write(R_SPEED, 0x02); g.write(R_MODE, 0x08);
        say("done");
    }
}
pub(super) fn handles(sub: u16) -> bool { CARDS.iter().any(|c| c.0 == sub) }
