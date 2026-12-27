//! Shared types for the built-in device drivers, and the per-driver host threads.
//! Every driver's devices live on their own thread, so a slow bus (USB, I2C, IOCTL)
//! never delays frames for the other devices. Only the newest frame per device is kept.

use serde::Serialize;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

pub type Rgb = [u8; 3];

pub mod flag {
    pub const SPEED: u32 = 1;
    pub const BRIGHTNESS: u32 = 16;
    pub const PER_LED: u32 = 32;
    pub const SPECIFIC: u32 = 64;
}
pub mod color_mode {
    pub const NONE: u32 = 0;
    pub const PER_LED: u32 = 1;
    pub const SPECIFIC: u32 = 2;
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct Mode {
    pub name: String,
    pub value: i32,
    pub flags: u32,
    #[serde(rename = "speedMin")]
    pub speed_min: i32,
    #[serde(rename = "speedMax")]
    pub speed_max: i32,
    #[serde(rename = "brightnessMin")]
    pub brightness_min: i32,
    #[serde(rename = "brightnessMax")]
    pub brightness_max: i32,
    #[serde(rename = "colorsMin")]
    pub colors_min: i32,
    #[serde(rename = "colorsMax")]
    pub colors_max: i32,
    pub speed: i32,
    pub brightness: i32,
    pub direction: i32,
    #[serde(rename = "colorMode")]
    pub color_mode: u32,
    pub colors: Vec<Rgb>,
}

impl Mode {
    pub fn new(name: &str, value: i32) -> Self {
        Mode { name: name.into(), value, ..Default::default() }
    }
    pub fn direct(value: i32) -> Self {
        Mode { flags: flag::PER_LED, color_mode: color_mode::PER_LED, ..Mode::new("Direct", value) }
    }
    pub fn one_color(name: &str, value: i32, extra_flags: u32, color: Rgb) -> Self {
        Mode { flags: flag::SPECIFIC | extra_flags, color_mode: color_mode::SPECIFIC, colors_min: 1, colors_max: 1, colors: vec![color], ..Mode::new(name, value) }
    }
}

#[derive(Clone, Debug, Default)]
pub struct HwOpts {
    pub colors: Option<Vec<Rgb>>,
    pub speed: Option<i32>,
    pub brightness: Option<i32>,
    pub direction: Option<i32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Zone {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: u32, // 0 single, 1 linear, 2 matrix
    #[serde(rename = "ledsCount")]
    pub leds: usize,
    #[serde(rename = "ledsMin")]
    pub min: usize,
    #[serde(rename = "ledsMax")]
    pub max: usize,
}

impl Zone {
    pub fn fixed(name: &str, kind: u32, n: usize) -> Self { Zone { name: name.into(), kind, leds: n, min: n, max: n } }
    pub fn sized(name: &str, n: usize, min: usize, max: usize) -> Self { Zone { name: name.into(), kind: 1, leds: n, min, max } }
}

/// Static description of a device, as the engine and UI see it.
#[derive(Clone, Debug, Serialize, Default)]
pub struct Info {
    pub name: String,
    pub vendor: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub description: String,
    pub location: String,
    pub serial: String,
    pub version: String,
    pub zones: Vec<Zone>,
    pub modes: Vec<Mode>,
    pub min_frame_ms: u64,
    pub slow_direct: bool,
    pub hw_assist: bool,
}

/// One controllable device. Implementations own their bus handle.
pub trait Device: Send {
    fn info(&self) -> &Info;
    fn info_mut(&mut self) -> &mut Info;
    fn set_direct(&mut self) {}
    fn set_colors(&mut self, colors: &[Rgb]);
    fn set_hardware_mode(&mut self, _mode: &Mode, _opts: &HwOpts) {}
    /// Change the LED count of a resizable zone.
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let z = match self.info_mut().zones.get_mut(zone) { Some(z) => z, None => return false };
        if z.min == z.max { return false; }
        z.leds = count.clamp(z.min, z.max);
        true
    }
    /// Called about once a second (keep-alive for controllers that time out).
    fn idle(&mut self) {}
    /// Battery level of a wireless device, read about once a minute. None when it has no battery or can't say.
    fn battery(&mut self) -> Option<Battery> { None }
    /// True while the device is still fading towards its last colours; it then gets tick() about every frame.
    fn easing(&self) -> bool { false }
    fn tick(&mut self) {}
    fn set_rate(&mut self, _fps: f64) {}
    fn close(&mut self) {}
}

pub enum Detected {
    Ok(Box<dyn Device>),
    Err(String),
}

// ------------------------------------------------------------------ host thread

pub enum Msg {
    Frame(usize, Vec<Rgb>),
    Direct(usize),
    Mode(usize, String, HwOpts),
    /// The device's update-rate limit from the Devices page (0 = full rate).
    Rate(usize, f64),
    Resize(usize, usize, usize, Sender<Option<Info>>),
    Close(Sender<()>),
}

#[derive(Default, Clone, Serialize)]
pub struct Stats {
    pub sends: u64,
    pub ms: f64,
    pub battery: Option<Battery>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

pub struct Host {
    pub name: String,
    pub tx: Sender<Msg>,
    pub infos: Vec<Info>,
    pub stats: std::sync::Arc<std::sync::Mutex<Vec<Stats>>>,
}

impl Host {
    pub fn start(name: &str, devices: Vec<Box<dyn Device>>) -> Host {
        let (tx, rx) = channel();
        let infos = devices.iter().map(|d| d.info().clone()).collect::<Vec<_>>();
        let stats = std::sync::Arc::new(std::sync::Mutex::new(vec![Stats::default(); devices.len()]));
        let st = stats.clone();
        let tname = format!("driver: {name}");
        thread::Builder::new().name(tname).spawn(move || run(devices, rx, st)).expect("spawn driver thread");
        Host { name: name.into(), tx, infos, stats }
    }
}

fn run(mut devices: Vec<Box<dyn Device>>, rx: Receiver<Msg>, stats: std::sync::Arc<std::sync::Mutex<Vec<Stats>>>) {
    let mut pending: HashMap<usize, Vec<Rgb>> = HashMap::new();
    let mut last: Vec<Option<Instant>> = vec![None; devices.len()];
    let mut last_idle = Instant::now();
    let mut next_battery = Instant::now() + Duration::from_secs(4);
    loop {
        // Wait for the next message, or until the earliest pending frame is due.
        let now = Instant::now();
        let mut wait = Duration::from_millis(1000);
        for i in pending.keys() {
            let due = last[*i].map(|t| t + Duration::from_millis(devices[*i].info().min_frame_ms)).unwrap_or(now);
            wait = wait.min(due.saturating_duration_since(now));
        }
        if devices.iter().any(|d| d.easing()) { wait = wait.min(Duration::from_millis(33)); }
        match rx.recv_timeout(wait) {
            Ok(Msg::Frame(i, c)) => { pending.insert(i, c); }
            Ok(Msg::Direct(i)) => { if let Some(d) = devices.get_mut(i) { d.set_direct(); } }
            Ok(Msg::Rate(i, fps)) => { if let Some(d) = devices.get_mut(i) { d.set_rate(fps); } }
            Ok(Msg::Mode(i, name, opts)) => {
                pending.remove(&i);
                if let Some(d) = devices.get_mut(i) {
                    if let Some(m) = d.info().modes.iter().find(|m| m.name == name).cloned() { d.set_hardware_mode(&m, &opts); }
                }
            }
            Ok(Msg::Resize(i, z, n, reply)) => {
                let r = devices.get_mut(i).and_then(|d| if d.resize_zone(z, n) { Some(d.info().clone()) } else { None });
                let _ = reply.send(r);
            }
            Ok(Msg::Close(reply)) => {
                for (i, c) in pending.drain() { if let Some(d) = devices.get_mut(i) { d.set_colors(&c); } }
                for d in devices.iter_mut() { d.close(); }
                let _ = reply.send(());
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => { for d in devices.iter_mut() { d.close(); } return; }
        }
        // Send every frame that is due.
        let now = Instant::now();
        let due: Vec<usize> = pending.keys().copied().filter(|i| {
            last[*i].map(|t| now >= t + Duration::from_millis(devices[*i].info().min_frame_ms)).unwrap_or(true)
        }).collect();
        for i in due {
            if let Some(c) = pending.remove(&i) {
                last[i] = Some(Instant::now());
                let t0 = Instant::now();
                devices[i].set_colors(&c);
                if let Ok(mut s) = stats.lock() { if let Some(s) = s.get_mut(i) { s.sends += 1; s.ms += t0.elapsed().as_secs_f64() * 1000.0; } }
            }
        }
        for (i, d) in devices.iter_mut().enumerate() {
            if !pending.contains_key(&i) && d.easing() && last[i].map(|t| t.elapsed() >= Duration::from_millis(d.info().min_frame_ms)).unwrap_or(true) {
                last[i] = Some(Instant::now());
                d.tick();
            }
        }
        if last_idle.elapsed() >= Duration::from_secs(1) {
            last_idle = Instant::now();
            for d in devices.iter_mut() { d.idle(); }
        }
        // Battery levels change slowly: read them a few seconds after start, then once a minute.
        if Instant::now() >= next_battery {
            next_battery = Instant::now() + Duration::from_secs(60);
            let levels: Vec<Option<Battery>> = devices.iter_mut().map(|d| d.battery()).collect();
            if let Ok(mut s) = stats.lock() { for (s, b) in s.iter_mut().zip(levels) { s.battery = b; } }
        }
    }
}

pub fn sleep_ms(ms: u64) { thread::sleep(Duration::from_millis(ms)); }
