//! Lighting engine: owns the device hosts, renders effects every frame and streams the LED colours
//! to every device under software control. Same behaviour as the 1.x engine (hardware assist, slow
//! direct devices, still-frame idling, virtual LED counts, colour order, identify flash).

use crate::device::{color_mode, Host, HwOpts, Info, Mode, Msg, Rgb};
use crate::effects::{self, Audio, Ctx, Instance, Screen, C, P};
use crate::store::Store;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

pub struct EZone { pub name: String, pub kind: u32, pub count: usize, pub min: usize, pub max: usize, pub fixed: bool, pub phys_count: usize, pub phys_start: usize, pub start: usize, pub virt: bool, pub index: usize }

pub struct Dev {
    pub index: usize,
    pub key: String,
    pub info: Info,
    pub host: usize,
    pub local: usize,
    pub zones: Vec<EZone>,
    pub leds: usize,
    pub phys_leds: usize,
    pub remap: bool,
    pub per_led: bool,
    pub active_mode: usize,
    buf: Vec<C>,
    sent: Option<Vec<u8>>,
    applied: Option<String>,
    assist: Option<String>,
    slow_sig: Option<String>,
    flash_custom: bool,
    last_send: Option<Instant>,
    rate: f64,
}

struct Target { d: usize, z: usize, reverse: bool }
struct Group { effect: String, targets: Vec<Target>, inst_key: String, p: P }
struct Plan { groups: Vec<Group>, off: Vec<Target>, still: bool }

#[derive(Default, Clone, Copy, PartialEq)]
pub struct Needs { pub audio: bool, pub screen: bool }

pub struct Engine {
    pub hosts: Vec<Host>,
    pub devices: Vec<Dev>,
    pub status: Value,
    plan: Option<Plan>,
    plan_id: u64,
    plan_at: Instant,
    instances: HashMap<String, Instance>,
    pub audio: Audio,
    pub screen: Screen,
    pub cpu: f32,
    cpu_prev: Option<(u64, u64)>,
    cpu_at: Instant,
    t0: Instant,
    last: Instant,
    still_at: Option<Instant>,
    frames: u32,
    fps_t: Instant,
    pub preview: bool,
    /// Lights temporarily off (PC locked, display off or asleep) without changing the saved power setting.
    pub blank: bool,
    /// Brightness limit from the schedule (1.0 = none).
    pub cap: f32,
    pub needs: Needs,
    flash: Option<(String, Instant)>,
}

pub fn zone_key(dev: &str, zone: &str) -> String { format!("{dev}::{zone}") }

/// What the engine wants done after a tick (sent by the caller, outside the core lock).
#[derive(Default)]
pub struct TickOut { pub frame: Option<Value>, pub status: bool, pub needs: Option<Needs>, pub idle: bool }

impl Engine {
    pub fn new() -> Self {
        let now = Instant::now();
        Engine {
            hosts: vec![], devices: vec![], status: json!({ "connected": false, "connecting": false, "error": "", "drivers": [], "errors": [], "fps": 0 }),
            plan: None, plan_id: 0, plan_at: now, instances: HashMap::new(), audio: Audio::default(), screen: Screen::default(), cpu: 0.0, cpu_prev: None, cpu_at: now,
            t0: now, last: now, still_at: None, frames: 0, fps_t: now, preview: true, blank: false, cap: 1.0, needs: Needs::default(), flash: None,
        }
    }

    fn send(&self, d: &Dev, m: Msg) { if let Some(h) = self.hosts.get(d.host) { let _ = h.tx.send(m); } }

    /// Installs freshly detected devices (from new hosts) and applies saved zone sizes.
    pub fn install(&mut self, store: &Store, hosts: Vec<Host>, errors: Vec<String>) {
        self.hosts = hosts;
        let mut list: Vec<(usize, usize, Info)> = vec![];
        for (hi, h) in self.hosts.iter().enumerate() { for (li, info) in h.infos.iter().enumerate() { list.push((hi, li, info.clone())); } }
        let names: Vec<String> = list.iter().map(|x| x.2.name.clone()).collect();
        self.devices = list.into_iter().enumerate().map(|(index, (host, local, info))| {
            let same: Vec<usize> = names.iter().enumerate().filter(|(_, n)| **n == info.name).map(|(i, _)| i).collect();
            let key = if same.len() > 1 { format!("{} #{}", info.name, same.iter().position(|i| *i == index).unwrap() + 1) } else { info.name.clone() };
            let direct = info.modes.iter().position(|m| m.name == "Direct");
            Dev { index, key, host, local, per_led: direct.is_some(), active_mode: direct.unwrap_or(0), info, zones: vec![], leds: 0, phys_leds: 0, remap: false, buf: vec![], sent: None, applied: None, assist: None, slow_sig: None, flash_custom: false, last_send: None, rate: 0.0 }
        }).collect();
        self.status["drivers"] = json!(self.hosts.iter().map(|h| h.name.clone()).collect::<Vec<_>>());
        self.status["errors"] = json!(errors);
        self.status["connected"] = json!(true);
        self.status["connecting"] = json!(false);
        self.status["error"] = json!("");
        self.refresh(store);
    }

    /// Re-reads zone layouts: applies saved LED counts to resizable zones and sets up virtual LED counts.
    pub fn refresh(&mut self, store: &Store) {
        let sizes = store.settings().get("zoneSizes").cloned().unwrap_or(json!({}));
        for i in 0..self.devices.len() {
            let mut wants = vec![];
            {
                let d = &self.devices[i];
                for (zi, z) in d.info.zones.iter().enumerate() {
                    if let Some(w) = sizes.get(zone_key(&d.key, &z.name)).and_then(|v| v.as_f64()) {
                        let w = w.round().max(0.0) as usize;
                        if z.min != z.max && w != z.leds { wants.push((zi, w.clamp(z.min, z.max))); }
                    }
                }
            }
            for (zi, w) in wants {
                let (tx, rx) = channel();
                self.send(&self.devices[i], Msg::Resize(self.devices[i].local, zi, w, tx));
                if let Ok(Some(info)) = rx.recv_timeout(Duration::from_secs(3)) { self.devices[i].info = info; }
            }
        }
        for d in self.devices.iter_mut() {
            let (mut start, mut pstart) = (0, 0);
            d.remap = false;
            d.zones = d.info.zones.iter().enumerate().map(|(zi, z)| {
                let fixed = z.min == z.max;
                let mut count = z.leds; let mut virt = false;
                if let Some(w) = sizes.get(zone_key(&d.key, &z.name)).and_then(|v| v.as_f64()) {
                    if fixed && w > 0.0 && w.round() as usize != z.leds { count = (w.round() as usize).min(300); virt = true; d.remap = true; }
                }
                let ez = EZone { name: z.name.clone(), kind: z.kind, count, min: z.min, max: z.max, fixed, phys_count: z.leds, phys_start: pstart, start, virt, index: zi };
                start += count; pstart += z.leds;
                ez
            }).collect();
            d.leds = start; d.phys_leds = pstart;
            d.buf = vec![[0.0; 3]; start];
            d.sent = None; d.applied = None;
        }
        self.plan = None;
        self.apply_modes(store, true);
    }

    pub fn summary(&self) -> Value {
        Value::Array(self.devices.iter().map(|d| json!({
            "index": d.index, "key": d.key, "name": d.info.name, "vendor": d.info.vendor, "type": d.info.kind, "description": d.info.description,
            "location": d.info.location, "serial": d.info.serial, "version": d.info.version, "perLed": d.per_led, "ledCount": d.leds,
            "modes": d.info.modes.iter().map(|m| json!({
                "name": m.name, "flags": m.flags, "speedMin": m.speed_min, "speedMax": m.speed_max, "speed": m.speed,
                "brightnessMin": m.brightness_min, "brightnessMax": m.brightness_max, "brightness": m.brightness,
                "colorsMin": m.colors_min, "colorsMax": m.colors_max, "colorMode": m.color_mode, "direction": m.direction,
                "colors": m.colors.iter().map(effects::rgb_to_hex).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "activeMode": d.active_mode,
            "zones": d.zones.iter().map(|z| json!({ "name": z.name, "type": z.kind, "count": z.count, "min": z.min, "max": z.max, "fixed": z.fixed, "physical": z.phys_count, "virtual": z.virt, "start": z.start, "matrix": null })).collect::<Vec<_>>(),
        })).collect())
    }

    /// Battery levels by device key, for the devices that report one.
    pub fn batteries(&self) -> Value {
        let mut o = serde_json::Map::new();
        for d in &self.devices {
            let Some(h) = self.hosts.get(d.host) else { continue };
            let b = h.stats.lock().ok().and_then(|s| s.get(d.local).and_then(|x| x.battery));
            if let Some(b) = b { o.insert(d.key.clone(), json!({ "percent": b.percent, "charging": b.charging, "name": d.info.name })); }
        }
        Value::Object(o)
    }

    pub fn stats(&self) -> Value {
        Value::Array(self.hosts.iter().map(|h| {
            let s = h.stats.lock().map(|s| s.clone()).unwrap_or_default();
            json!({ "driver": h.name, "devices": s })
        }).collect())
    }

    // ---------- configuration ----------
    pub fn dev_cfg(store: &Store, d: &Dev) -> Map<String, Value> {
        let mut o = json!({ "mode": if d.per_led { "software" } else { "hardware" }, "brightness": 100, "balance": [100, 100, 100], "reverse": false, "hw": null }).as_object().unwrap().clone();
        if let Some(p) = store.profile().get("devices").and_then(|x| x.get(&d.key)).and_then(|x| x.as_object()) { for (k, v) in p { o.insert(k.clone(), v.clone()); } }
        o
    }
    fn zone_cfg(store: &Store, d: &Dev, z: &EZone) -> Map<String, Value> {
        let mut o = Map::new();
        o.insert("source".into(), json!("sync"));
        if let Some(p) = store.profile().get("zones").and_then(|x| x.get(zone_key(&d.key, &z.name))).and_then(|x| x.as_object()) { for (k, v) in p { o.insert(k.clone(), v.clone()); } }
        o
    }

    /// Called whenever the profile / power state changes.
    pub fn apply_modes(&mut self, store: &Store, force: bool) {
        self.plan = None;
        let power = store.setting_bool("power") && !self.blank;
        for i in 0..self.devices.len() {
            let cfg = Self::dev_cfg(store, &self.devices[i]);
            let cm = cfg.get("mode").and_then(|v| v.as_str()).unwrap_or("software").to_string();
            let mode = if power { cm.clone() } else if cm == "untouched" { cm.clone() } else { "off".into() };
            let hw = cfg.get("hw").cloned().unwrap_or(Value::Null);
            let sig = json!([mode, if mode == "hardware" { hw.clone() } else { Value::Null }]).to_string();
            let d = &mut self.devices[i];
            if !force && d.applied.as_deref() == Some(&sig) { continue; }
            d.applied = Some(sig); d.sent = None; d.assist = None; d.slow_sig = None;
            let d = &self.devices[i];
            match mode.as_str() {
                "software" => self.send(d, Msg::Direct(d.local)),
                "off" => {
                    let off = d.info.modes.iter().find(|m| m.name.eq_ignore_ascii_case("off"));
                    if let (Some(off), false) = (off, d.per_led) { self.send(d, Msg::Mode(d.local, off.name.clone(), HwOpts::default())); }
                    else { self.send(d, Msg::Direct(d.local)); self.send(d, Msg::Frame(d.local, vec![[0, 0, 0]; d.phys_leds])); }
                }
                "hardware" => {
                    let hwn = hw.get("mode").and_then(|v| v.as_str()).unwrap_or("");
                    let m = d.info.modes.iter().find(|m| m.name == hwn).or_else(|| d.info.modes.iter().find(|m| !m.name.to_lowercase().contains("direct"))).or(d.info.modes.first());
                    if let Some(m) = m {
                        let opts = hw_opts(m, &hw);
                        self.send(d, Msg::Mode(d.local, m.name.clone(), opts));
                    }
                }
                _ => {}
            }
        }
    }

    pub fn invalidate(&mut self) { self.plan = None; }
    pub fn identify(&mut self, key: &str) { self.flash = Some((key.into(), Instant::now() + Duration::from_millis(2500))); }
    pub fn reset_sent(&mut self) { for d in self.devices.iter_mut() { d.sent = None; } }

    fn build_plan(&mut self, store: &Store) -> (Plan, Needs) {
        let prof = store.profile();
        let mut groups: Vec<(String, String, Value, Vec<Target>)> = vec![];
        let (mut sync, mut off) = (vec![], vec![]);
        for (di, d) in self.devices.iter().enumerate() {
            let cfg = Self::dev_cfg(store, d);
            if cfg.get("mode").and_then(|v| v.as_str()) != Some("software") { continue; }
            let reverse = cfg.get("reverse").and_then(|v| v.as_bool()).unwrap_or(false);
            for (zi, z) in d.zones.iter().enumerate() {
                if z.count == 0 { continue; }
                let zc = Self::zone_cfg(store, d, z);
                let t = Target { d: di, z: zi, reverse };
                match (zc.get("source").and_then(|v| v.as_str()), zc.get("effect").and_then(|v| v.as_str())) {
                    (Some("off"), _) => off.push(t),
                    (Some("custom"), Some(e)) if !e.is_empty() => groups.push((format!("z:{}", zone_key(&d.key, &z.name)), e.into(), zc.get("params").cloned().unwrap_or(json!({})), vec![t])),
                    _ => sync.push(t),
                }
            }
        }
        let ge = prof.get("global").and_then(|g| g.get("effect")).and_then(|v| v.as_str()).unwrap_or("rainbowWave").to_string();
        let gp = prof.get("global").and_then(|g| g.get("params")).cloned().unwrap_or(json!({}));
        if prof.get("span").and_then(|v| v.as_bool()).unwrap_or(true) { if !sync.is_empty() { groups.push(("sync".into(), ge.clone(), gp.clone(), sync)); } }
        else { for t in sync { let d = &self.devices[t.d]; let k = format!("sync:{}", zone_key(&d.key, &d.zones[t.z].name)); groups.push((k, ge.clone(), gp.clone(), vec![t])); } }

        let mut used = HashSet::new();
        let mut needs = Needs::default();
        self.plan_id += 1; self.plan_at = Instant::now();
        let mut out = vec![];
        for (key, effect, params, targets) in groups {
            let n: usize = targets.iter().map(|t| self.devices[t.d].zones[t.z].count).sum();
            let ik = format!("{key}|{effect}|{n}");
            used.insert(ik.clone());
            self.instances.entry(ik.clone()).or_insert_with(|| Instance::new(&effect, n));
            match effects::needs(&effect) { Some("audio") => needs.audio = true, Some("screen") => needs.screen = true, _ => {} }
            let p = effects::resolve(&effect, &params);
            out.push(Group { effect, targets, inst_key: ik, p });
        }
        self.instances.retain(|k, _| used.contains(k));
        let still = out.iter().all(|g| g.effect == "static" || (g.effect == "gradient" && !(g.p.n("speed") > 0.0)));
        (Plan { groups: out, off, still }, needs)
    }

    /// Software effect -> the device's own animation, for hardware that can't show a live stream smoothly.
    fn assist_for(&self, di: usize, k: f32) -> Option<(Mode, HwOpts)> {
        let plan = self.plan.as_ref()?;
        let g = plan.groups.iter().find(|g| g.targets.iter().any(|t| t.d == di))?;
        let d = &self.devices[di];
        let p = &g.p; let id = g.effect.as_str();
        let pick = |names: &[&str]| d.info.modes.iter().find(|m| names.contains(&m.name.as_str())).cloned();
        let white: C = [255.0, 255.0, 255.0];
        let ci = |key: &str, i: usize| p.cs(key).get(i).copied();
        let c1 = |key: &str| if p.cs(key).is_empty() { None } else { Some(p.c(key)) };
        let first = |a: Option<C>, b: Option<C>| a.or(b).unwrap_or(white);
        let (m, colors): (Option<Mode>, Option<Vec<C>>) = match id {
            "breathing" => (pick(&["Breathing"]), Some(vec![first(ci("colors", 0), None)])),
            "spectrum" | "rainbowWave" | "plasma" => (pick(&["Spectrum", "Rainbow"]), None),
            "strobe" => (pick(&["Flashing"]), Some(vec![first(ci("colors", 0), None)])),
            "heartbeat" => (pick(&["Double Flashing"]), Some(vec![first(c1("color"), None)])),
            "police" => (pick(&["Double Flashing"]), Some(vec![first(c1("a"), None)])),
            _ if id == "colorWave" || (id == "gradient" && p.n("speed") > 0.0) => (pick(&["Fade In"]), Some(vec![first(ci("colors", 0), None), first(ci("colors", 1), ci("colors", 0))])),
            _ => {
                let fire = |pal: &str| -> [C; 2] { match pal {
                    "blue" => [[0.0, 64.0, 255.0], [0.0, 192.0, 255.0]], "green" => [[32.0, 255.0, 0.0], [160.0, 255.0, 64.0]],
                    "purple" => [[128.0, 0.0, 255.0], [255.0, 64.0, 255.0]], _ => [[255.0, 32.0, 0.0], [255.0, 140.0, 0.0]] } };
                let two: Option<[Option<C>; 2]> = match id {
                    "fire" => { let f = fire(p.s("palette")); Some([Some(f[0]), Some(f[1])]) }
                    "aurora" => Some([ci("colors", 0), ci("colors", 2).or(ci("colors", 1))]),
                    "ocean" => Some([ci("colors", 1), ci("colors", 2)]),
                    "comet" => Some([c1("color"), c1("background")]),
                    "twinkle" | "ripple" | "marquee" => Some([ci("colors", 0), ci("colors", 1).or(c1("background"))]),
                    _ => None,
                };
                match two { Some([a, b]) => (pick(&["Fade In"]), Some(vec![first(a, None), first(b, a)])), None => (None, None) }
            }
        };
        let m = m?;
        let mut opts = HwOpts::default();
        if m.brightness_max != 0 { opts.brightness = Some((m.brightness_min).max((m.brightness_max as f32 * k.min(1.0)).round() as i32)); }
        if m.speed_max > m.speed_min {
            let sp = if p.has("speed") { p.n("speed") } else { 50.0 };
            opts.speed = Some(m.speed_min + (((m.speed_max - m.speed_min) as f32) * sp.clamp(0.0, 100.0) / 100.0).round() as i32);
        }
        if let Some(cs) = colors {
            opts.colors = Some(cs.iter().map(|c| if m.brightness_max != 0 { to_u8(*c, 1.0) } else { to_u8(*c, k.min(1.0)) }).collect());
        }
        Some((m, opts))
    }

    /// One frame. `now` drives the effects; returns what to emit.
    pub fn tick(&mut self, store: &Store) -> TickOut {
        let mut out = TickOut::default();
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        let t = now.duration_since(self.t0).as_secs_f32();
        if self.cpu_at.elapsed() >= Duration::from_millis(500) { self.cpu_at = now; self.sample_cpu(); }
        let flashing = self.flash.as_ref().filter(|f| f.1 > now).map(|f| f.0.clone());
        // Lights off: nothing is sent, so don't render effects or capture audio / the screen either.
        if (!store.setting_bool("power") || self.blank) && flashing.is_none() {
            if self.needs != Needs::default() { self.needs = Needs::default(); out.needs = Some(self.needs); }
            self.frames += 1;
            if now.duration_since(self.fps_t) >= Duration::from_secs(1) { self.status["fps"] = json!(0); self.frames = 0; self.fps_t = now; out.status = true; }
            out.idle = true;
            return out;
        }
        // Nothing moves (static colours): refresh only twice a second instead of every frame.
        if self.plan.as_ref().map(|p| p.still).unwrap_or(false) && flashing.is_none() && self.still_at.map(|s| now.duration_since(s) < Duration::from_millis(500)).unwrap_or(false) {
            return out;
        }
        self.still_at = Some(now);
        if self.plan.is_none() {
            let (plan, needs) = self.build_plan(store);
            self.plan = Some(plan);
            if needs != self.needs { self.needs = needs; out.needs = Some(needs); }
        }
        let power = store.setting_bool("power") && !self.blank;
        let master = store.profile().get("brightness").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32 / 100.0 * self.cap;
        {
            let ctx = Ctx { t, dt, audio: &self.audio, cpu: self.cpu, screen: &self.screen };
            let plan = self.plan.as_ref().unwrap();
            for g in plan.groups.iter() {
                let Some(inst) = self.instances.get_mut(&g.inst_key) else { continue };
                let rendered = inst.render(&ctx, &g.p);
                let mut o = 0;
                for tg in g.targets.iter() {
                    let d = &mut self.devices[tg.d];
                    let z = &d.zones[tg.z];
                    let (n, start) = (z.count, z.start);
                    for i in 0..n { let src = rendered.get(o + if tg.reverse { n - 1 - i } else { i }).copied().unwrap_or([0.0; 3]); if let Some(b) = d.buf.get_mut(start + i) { *b = src; } }
                    o += n;
                }
            }
            for tg in plan.off.iter() { let d = &mut self.devices[tg.d]; let (n, s) = (d.zones[tg.z].count, d.zones[tg.z].start); for i in 0..n { d.buf[s + i] = [0.0; 3]; } }
        }

        let mut frame = Map::new();
        let on = (now.duration_since(self.t0).as_millis() / 250) % 2 == 0;
        let order_map = store.settings().get("colorOrder").cloned().unwrap_or(json!({}));
        let rate_map = store.settings().get("maxRate").cloned().unwrap_or(json!({}));
        for di in 0..self.devices.len() {
            let cfg = Self::dev_cfg(store, &self.devices[di]);
            let is_flash = flashing.as_deref() == Some(self.devices[di].key.as_str());
            if (cfg.get("mode").and_then(|v| v.as_str()) != Some("software") || !power) && !is_flash { continue; }
            if is_flash && !self.devices[di].flash_custom { let d = &self.devices[di]; self.send(d, Msg::Direct(d.local)); self.devices[di].flash_custom = true; }
            let k = master * cfg.get("brightness").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32 / 100.0;
            let bal: Vec<f32> = cfg.get("balance").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(100.0) as f32).collect()).filter(|v: &Vec<f32>| v.len() == 3).unwrap_or(vec![100.0; 3]);
            let n = self.devices[di].leds;
            let mut bytes = vec![0u8; n * 3];
            for i in 0..n {
                let c = if is_flash { if on { [255.0; 3] } else { [0.0; 3] } } else { self.devices[di].buf[i] };
                let kk = if is_flash { 1.0 } else { k };
                for ch in 0..3 { bytes[i * 3 + ch] = (c[ch] * kk * bal[ch] / 100.0).clamp(0.0, 255.0) as u8; }
            }
            frame.insert(self.devices[di].index.to_string(), json!(bytes));
            // Devices that can't follow a live stream: run the matching built-in animation instead.
            if !is_flash && self.devices[di].info.hw_assist {
                if let Some((m, opts)) = self.assist_for(di, k) {
                    let sig = format!("{}|{:?}|{:?}|{:?}", m.name, opts.colors, opts.speed, opts.brightness);
                    if self.devices[di].assist.as_deref() != Some(&sig) {
                        self.devices[di].assist = Some(sig); self.devices[di].sent = None;
                        let d = &self.devices[di]; self.send(d, Msg::Mode(d.local, m.name.clone(), opts));
                    }
                    continue;
                }
                if self.devices[di].assist.is_some() {
                    let d = &mut self.devices[di]; d.assist = None; d.sent = None; d.slow_sig = None;
                    let d = &self.devices[di]; self.send(d, Msg::Direct(d.local));
                }
            }
            // Slow devices (each update is a full stored transaction) only get a frame once the lighting settles.
            if !is_flash && self.devices[di].info.slow_direct {
                let sig = format!("{}|{}|{:?}", self.plan_id, k, bal);
                if self.devices[di].slow_sig.as_deref() == Some(&sig) || now.duration_since(self.plan_at) < Duration::from_millis(400) { continue; }
                self.devices[di].slow_sig = Some(sig); self.devices[di].sent = None;
            }
            // Optional per-device update limit (e.g. the AE-5, whose driver is slow); the latest colours still get sent.
            let max = rate_map.get(&self.devices[di].key).and_then(|v| v.as_f64()).unwrap_or(0.0);
            if self.devices[di].rate != max { self.devices[di].rate = max; let d = &self.devices[di]; self.send(d, Msg::Rate(d.local, max)); }
            if !is_flash && max > 0.0 && self.devices[di].last_send.map(|t| now.duration_since(t).as_secs_f64() < 1.0 / max).unwrap_or(false) { continue; }
            if self.devices[di].sent.as_deref() != Some(&bytes[..]) {
                self.devices[di].last_send = Some(now);
                let d = &self.devices[di];
                let mut cols: Vec<Rgb> = if d.remap {
                    // Resample each zone's virtual LEDs onto its physical LEDs (centre sample keeps colours vivid).
                    let mut c = vec![[0u8; 3]; d.phys_leds];
                    for z in d.zones.iter() { for p in 0..z.phys_count {
                        let v = z.start + (z.count.saturating_sub(1)).min(((p as f32 + 0.5) * z.count as f32 / z.phys_count as f32).floor() as usize);
                        c[z.phys_start + p] = [bytes[v * 3], bytes[v * 3 + 1], bytes[v * 3 + 2]];
                    } }
                    c
                } else { (0..n).map(|i| [bytes[i * 3], bytes[i * 3 + 1], bytes[i * 3 + 2]]).collect() };
                if let Some(order) = order_map.get(&d.key).and_then(|v| v.as_str()).filter(|o| *o != "RGB" && o.len() == 3) {
                    let ix: Vec<usize> = order.chars().map(|ch| "RGB".find(ch).unwrap_or(0)).collect();
                    for c in cols.iter_mut() { *c = [c[ix[0]], c[ix[1]], c[ix[2]]]; }
                }
                self.send(d, Msg::Frame(d.local, cols));
                self.devices[di].sent = Some(bytes);
            }
        }
        // When an identify flash ends, put the device back the way the profile wants it.
        let mut reapply = false;
        for d in self.devices.iter_mut() { if d.flash_custom && flashing.as_deref() != Some(d.key.as_str()) { d.flash_custom = false; d.applied = None; reapply = true; } }
        if reapply { self.apply_modes(store, false); }

        self.frames += 1;
        if now.duration_since(self.fps_t) >= Duration::from_secs(1) { self.status["fps"] = json!(self.frames); self.frames = 0; self.fps_t = now; out.status = true; }
        let fps = store.settings().get("fps").and_then(|v| v.as_u64()).unwrap_or(30);
        if self.preview && self.frames % (if fps > 30 { 2 } else { 1 }) == 0 { out.frame = Some(Value::Object(frame)); }
        out
    }

    fn sample_cpu(&mut self) {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetSystemTimes;
        let (mut i, mut k, mut u) = (FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }, FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }, FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 });
        if unsafe { GetSystemTimes(&mut i, &mut k, &mut u) } == 0 { return; }
        let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
        let (idle, total) = (f(i), f(k) + f(u)); // kernel time includes idle time
        if let Some((pi, pt)) = self.cpu_prev {
            let (di, dt) = (idle.saturating_sub(pi), total.saturating_sub(pt));
            let load = if dt > 0 { 1.0 - di as f32 / dt as f32 } else { 0.0 };
            self.cpu = self.cpu * 0.5 + load.clamp(0.0, 1.0) * 0.5;
        }
        self.cpu_prev = Some((idle, total));
    }

    /// Takes the hosts out (to close them outside the lock).
    pub fn take_hosts(&mut self) -> Vec<Host> {
        self.devices.clear(); self.plan = None;
        self.status["connected"] = json!(false);
        std::mem::take(&mut self.hosts)
    }

    /// What to do with the lights on exit.
    pub fn exit_lights(&mut self, store: &Store, mode: &str) {
        for d in self.devices.iter() {
            if mode == "off" { self.send(d, Msg::Direct(d.local)); self.send(d, Msg::Frame(d.local, vec![[0, 0, 0]; d.phys_leds])); }
            else if mode == "hardware" {
                let m = d.info.modes.iter().find(|m| { let n = m.name.to_lowercase(); n.contains("rainbow") || n.contains("spectrum") })
                    .or_else(|| d.info.modes.iter().find(|m| { let n = m.name.to_lowercase(); !n.contains("direct") && !n.contains("off") }));
                if let Some(m) = m { self.send(d, Msg::Mode(d.local, m.name.clone(), HwOpts::default())); }
            }
        }
        let _ = store;
    }
}

pub fn close_hosts(hosts: Vec<Host>) {
    let waits: Vec<_> = hosts.iter().map(|h| { let (tx, rx) = channel(); let _ = h.tx.send(Msg::Close(tx)); rx }).collect();
    for w in waits { let _ = w.recv_timeout(Duration::from_secs(3)); }
}

fn to_u8(c: C, k: f32) -> Rgb { [(c[0] * k).round().clamp(0.0, 255.0) as u8, (c[1] * k).round().clamp(0.0, 255.0) as u8, (c[2] * k).round().clamp(0.0, 255.0) as u8] }

fn hw_opts(m: &Mode, hw: &Value) -> HwOpts {
    let mut colors: Vec<Rgb> = hw.get("colors").and_then(|v| v.as_array()).filter(|a| !a.is_empty()).map(|a| a.iter().map(effects::hex_to_u8).collect()).unwrap_or_else(|| m.colors.clone());
    colors.truncate(m.colors_max.max(0) as usize);
    while (colors.len() as i32) < m.colors_min { colors.push([255, 0, 80]); }
    let clamp_r = |v: i32, a: i32, b: i32| v.clamp(a.min(b), a.max(b));
    let num = |k: &str| hw.get(k).and_then(|v| v.as_f64()).map(|x| x as i32);
    HwOpts {
        colors: Some(if m.color_mode == color_mode::SPECIFIC || m.color_mode == color_mode::PER_LED { colors } else { m.colors.clone() }),
        speed: Some(num("speed").map(|s| clamp_r(s, m.speed_min, m.speed_max)).unwrap_or(m.speed)),
        brightness: Some(num("brightness").map(|s| clamp_r(s, m.brightness_min, m.brightness_max)).unwrap_or(m.brightness)),
        direction: Some(num("direction").unwrap_or(m.direction)),
    }
}
