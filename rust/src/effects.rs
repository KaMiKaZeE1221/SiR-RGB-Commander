//! Effect library: every effect, its parameters and maths (also used for the gallery and profile previews).

use serde_json::{json, Value};
use std::collections::HashMap;
use std::f32::consts::PI;

pub type C = [f32; 3];

// ------------------------------------------------------------------ helpers
fn clamp(v: f32, a: f32, b: f32) -> f32 { if v < a { a } else if v > b { b } else { v } }
fn c01(v: f32) -> f32 { clamp(v, 0.0, 1.0) }
fn fract(x: f32) -> f32 { x - x.floor() }
fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn smooth(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }

pub fn hsv(h: f32, s: f32, v: f32) -> C {
    let h = fract(h) * 6.0;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    let (r, g, b) = match i { 0 => (v, t, p), 1 => (q, v, p), 2 => (p, v, t), 3 => (p, q, v), 4 => (t, p, v), _ => (v, p, q) };
    [r * 255.0, g * 255.0, b * 255.0]
}

pub fn hex_to_rgb(v: &Value) -> C {
    if let Some(a) = v.as_array() {
        let g = |i: usize| a.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
        return [g(0), g(1), g(2)];
    }
    let mut h = v.as_str().unwrap_or("#000000").trim_start_matches('#').to_string();
    if h.len() == 3 { h = h.chars().flat_map(|c| [c, c]).collect(); }
    let n = u32::from_str_radix(&h, 16).unwrap_or(0);
    [((n >> 16) & 255) as f32, ((n >> 8) & 255) as f32, (n & 255) as f32]
}
pub fn rgb_to_hex(c: &[u8; 3]) -> String { format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) }
pub fn hex_to_u8(v: &Value) -> [u8; 3] { let c = hex_to_rgb(v); [c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8] }

fn mix(a: C, b: C, t: f32) -> C { [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)] }
fn scale(c: C, k: f32) -> C { [c[0] * k, c[1] * k, c[2] * k] }

fn gradient(cols: &[C], t: f32, wrap: bool) -> C {
    let n = cols.len();
    if n == 0 { return [0.0; 3]; }
    if n == 1 { return cols[0]; }
    if wrap {
        let t = fract(t) * n as f32;
        let i = t.floor() as usize;
        return mix(cols[i % n], cols[(i + 1) % n], smooth(t - i as f32));
    }
    let t = c01(t) * (n - 1) as f32;
    let i = ((t.floor()) as usize).min(n - 2);
    mix(cols[i], cols[i + 1], t - i as f32)
}

struct Noise { perm: [u8; 512] }
impl Noise {
    fn new() -> Self {
        let mut s: i64 = 1337;
        let mut p: Vec<u8> = (0..=255u8).collect();
        for i in (1..256usize).rev() { s = (s * 16807) % 2147483647; let j = (s % (i as i64 + 1)) as usize; p.swap(i, j); }
        let mut perm = [0u8; 512];
        for i in 0..512 { perm[i] = p[i & 255]; }
        Noise { perm }
    }
    fn hash2(&self, x: i32, y: i32) -> f32 {
        let a = self.perm[(x & 255) as usize] as i32;
        self.perm[((a + y) & 511) as usize] as f32 / 255.0
    }
    fn noise2(&self, x: f32, y: f32) -> f32 {
        let (xi, yi) = (x.floor() as i32, y.floor() as i32);
        let (xf, yf) = (smooth(x - xi as f32), smooth(y - yi as f32));
        let a = self.hash2(xi, yi); let b = self.hash2(xi + 1, yi); let c = self.hash2(xi, yi + 1); let d = self.hash2(xi + 1, yi + 1);
        lerp(lerp(a, b, xf), lerp(c, d, xf), yf)
    }
    fn fbm(&self, x: f32, y: f32) -> f32 { self.noise2(x, y) * 0.6 + self.noise2(x * 2.03, y * 2.1) * 0.3 + self.noise2(x * 4.1, y * 3.9) * 0.1 }
}
thread_local! { static NOISE: Noise = Noise::new(); }
fn noise2(x: f32, y: f32) -> f32 { NOISE.with(|n| n.noise2(x, y)) }
fn fbm(x: f32, y: f32) -> f32 { NOISE.with(|n| n.fbm(x, y)) }

fn spd(v: f32, k: f32) -> f32 { v / 50.0 * k }

/// Small xorshift random generator (effects only need "looks random").
pub struct Rng(u64);
impl Rng {
    pub fn new() -> Self { Rng(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1) }
    pub fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; ((self.0 >> 40) as f32) / ((1u64 << 24) as f32) }
}

// ------------------------------------------------------------------ parameter definitions
fn p_color(key: &str, label: &str, def: &str) -> Value { json!({ "key": key, "label": label, "type": "color", "default": def }) }
fn p_colors(key: &str, label: &str, def: &[&str]) -> Value { json!({ "key": key, "label": label, "type": "colors", "default": def, "min": 1, "max": 8 }) }
fn p_range(key: &str, label: &str, def: f64, min: f64, max: f64, unit: &str) -> Value { json!({ "key": key, "label": label, "type": "range", "default": def, "min": min, "max": max, "step": 1, "unit": unit }) }
fn p_toggle(key: &str, label: &str, def: bool) -> Value { json!({ "key": key, "label": label, "type": "toggle", "default": def }) }
fn p_select(key: &str, label: &str, def: &str, opts: &[(&str, &str)]) -> Value {
    json!({ "key": key, "label": label, "type": "select", "default": def, "options": opts.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>() })
}
fn speed() -> Value { p_range("speed", "Speed", 50.0, 1.0, 100.0, "") }

pub struct Def { pub id: &'static str, pub name: &'static str, pub category: &'static str, pub icon: &'static str, pub needs: Option<&'static str>, pub params: Vec<Value> }

pub fn effects() -> Vec<Def> {
    let d = |id, name, category, icon, needs, params| Def { id, name, category, icon, needs, params };
    vec![
        d("static", "Static", "Basic", "■", None, vec![p_color("color", "Color", "#ff0050")]),
        d("gradient", "Gradient", "Basic", "▤", None, vec![p_colors("colors", "Colors", &["#ff0080", "#7000ff", "#00c8ff"]), p_range("speed", "Drift", 0.0, 0.0, 100.0, ""), p_toggle("reverse", "Reverse", false)]),
        d("segments", "Segments", "Basic", "◧", None, vec![p_colors("colors", "Colors", &["#ff0050", "#00c8ff"]), p_range("repeat", "Repeat", 1.0, 1.0, 12.0, "×"), p_range("rotate", "Shift", 0.0, 0.0, 100.0, "%"), p_toggle("soft", "Soft edges", false), p_toggle("reverse", "Reverse", false)]),
        d("breathing", "Breathing", "Basic", "◐", None, vec![p_colors("colors", "Colors", &["#00c8ff", "#ff0080"]), speed(), p_range("floor", "Minimum level", 0.0, 0.0, 60.0, "%")]),
        d("spectrum", "Spectrum Cycle", "Basic", "◉", None, vec![speed(), p_range("saturation", "Saturation", 100.0, 0.0, 100.0, "%")]),
        d("strobe", "Strobe", "Basic", "✦", None, vec![p_colors("colors", "Colors", &["#ffffff"]), p_range("rate", "Rate", 6.0, 1.0, 25.0, " Hz"), p_range("duty", "Flash length", 25.0, 5.0, 90.0, "%")]),
        d("rainbowWave", "Rainbow Wave", "Waves", "🌈", None, vec![speed(), p_range("scale", "Wave size", 50.0, 5.0, 100.0, ""), p_range("saturation", "Saturation", 100.0, 0.0, 100.0, "%"), p_toggle("reverse", "Reverse", false)]),
        d("colorWave", "Color Wave", "Waves", "〰", None, vec![p_colors("colors", "Colors", &["#ff0040", "#7a00ff", "#00e0ff"]), speed(), p_range("scale", "Wave size", 50.0, 5.0, 100.0, ""), p_toggle("reverse", "Reverse", false)]),
        d("plasma", "Plasma", "Waves", "◍", None, vec![speed(), p_range("scale", "Detail", 50.0, 5.0, 100.0, ""), p_range("saturation", "Saturation", 100.0, 0.0, 100.0, "%")]),
        d("aurora", "Aurora", "Nature", "❋", None, vec![p_colors("colors", "Colors", &["#00ff90", "#00b0ff", "#8a2bff", "#ff2bd0"]), speed(), p_range("scale", "Detail", 40.0, 5.0, 100.0, "")]),
        d("fire", "Fire", "Nature", "🔥", None, vec![p_select("palette", "Palette", "classic", &[("classic", "Classic"), ("blue", "Blue flame"), ("green", "Toxic"), ("purple", "Arcane")]), speed(), p_range("intensity", "Intensity", 60.0, 10.0, 100.0, "")]),
        d("ocean", "Ocean", "Nature", "≋", None, vec![speed(), p_colors("colors", "Colors", &["#001a40", "#0060c0", "#00c8e0", "#a0fff0"])]),
        d("twinkle", "Starfield", "Particles", "✧", None, vec![p_colors("colors", "Star colors", &["#ffffff", "#80c0ff", "#ffd080"]), p_color("background", "Background", "#050010"), p_range("density", "Density", 40.0, 1.0, 100.0, ""), speed()]),
        d("ripple", "Ripples", "Particles", "◎", None, vec![p_colors("colors", "Colors", &["#00e0ff", "#ff00a0", "#ffe000"]), p_color("background", "Background", "#000000"), p_range("density", "Frequency", 35.0, 1.0, 100.0, ""), speed()]),
        d("comet", "Comet", "Motion", "☄", None, vec![p_color("color", "Color", "#00e0ff"), p_color("background", "Background", "#000000"), p_range("tail", "Tail length", 35.0, 5.0, 100.0, "%"), speed(), p_toggle("rainbow", "Rainbow head", false), p_toggle("bounce", "Bounce", false)]),
        d("marquee", "Marquee", "Motion", "⋯", None, vec![p_colors("colors", "Colors", &["#ff0000", "#000000"]), p_range("size", "Segment size", 20.0, 2.0, 100.0, ""), speed(), p_toggle("reverse", "Reverse", false)]),
        d("police", "Emergency", "Motion", "🚨", None, vec![p_color("a", "Color A", "#ff0000"), p_color("b", "Color B", "#0040ff"), speed()]),
        d("heartbeat", "Heartbeat", "Motion", "♥", None, vec![p_color("color", "Color", "#ff0030"), p_range("bpm", "BPM", 70.0, 30.0, 180.0, " bpm")]),
        d("audioSpectrum", "Audio Spectrum", "Reactive", "▥", Some("audio"), vec![p_colors("colors", "Colors (low → high)", &["#ff0040", "#ff8000", "#00ff80", "#0080ff"]), p_range("sensitivity", "Sensitivity", 60.0, 1.0, 100.0, ""), p_toggle("mirror", "Mirror from center", true), p_color("background", "Background", "#000000")]),
        d("audioPulse", "Beat Pulse", "Reactive", "◈", Some("audio"), vec![p_colors("colors", "Colors (change on beat)", &["#ff0060", "#00d0ff", "#a000ff", "#ffe000"]), p_select("band", "React to", "bass", &[("bass", "Bass"), ("mid", "Mids"), ("treble", "Treble"), ("level", "Everything")]), p_range("sensitivity", "Sensitivity", 60.0, 1.0, 100.0, ""), p_range("floor", "Idle glow", 8.0, 0.0, 50.0, "%")]),
        d("audioVu", "VU Meter", "Reactive", "▮", Some("audio"), vec![p_colors("colors", "Colors", &["#00ff40", "#ffe000", "#ff0000"]), p_range("sensitivity", "Sensitivity", 60.0, 1.0, 100.0, ""), p_toggle("mirror", "Mirror from center", false), p_color("background", "Background", "#000000")]),
        d("cpuLoad", "CPU Load", "Reactive", "⚙", Some("cpu"), vec![p_color("low", "Low load color", "#00ff60"), p_range("lowAt", "Low load (this color at or below)", 20.0, 0.0, 100.0, "%"), p_color("mid", "Medium load color", "#ffd000"), p_range("midAt", "Medium load (this color at)", 50.0, 0.0, 100.0, "%"), p_color("high", "High load color", "#ff0020"), p_range("highAt", "High load (this color at or above)", 85.0, 0.0, 100.0, "%"), p_select("style", "Style", "color", &[("color", "Color shift"), ("meter", "Meter bar")]), p_color("background", "Meter background", "#000000")]),
        d("screenAmbient", "Screen Ambient", "Reactive", "▭", Some("screen"), vec![p_select("mode", "Mapping", "spatial", &[("spatial", "Left → right across LEDs"), ("average", "Whole screen average")]), p_range("saturation", "Color boost", 40.0, 0.0, 100.0, "%"), p_range("smoothing", "Smoothing", 50.0, 0.0, 95.0, "%")]),
    ]
}

pub fn list_json() -> Value {
    Value::Array(effects().into_iter().map(|e| json!({ "id": e.id, "name": e.name, "category": e.category, "icon": e.icon, "needs": e.needs, "params": e.params })).collect())
}

pub fn needs(id: &str) -> Option<&'static str> { effects().into_iter().find(|e| e.id == id).and_then(|e| e.needs) }

/// Default parameter values of an effect (stored in new profiles).
pub fn defaults(id: &str) -> Value {
    let mut o = serde_json::Map::new();
    if let Some(e) = effects().into_iter().find(|e| e.id == id) { for p in e.params { o.insert(p["key"].as_str().unwrap().into(), p["default"].clone()); } }
    Value::Object(o)
}

// ------------------------------------------------------------------ resolved parameters
#[derive(Clone, Default)]
pub struct P { nums: HashMap<String, f32>, cols: HashMap<String, Vec<C>>, strs: HashMap<String, String> }
impl P {
    pub fn n(&self, k: &str) -> f32 { *self.nums.get(k).unwrap_or(&0.0) }
    pub fn b(&self, k: &str) -> bool { self.n(k) != 0.0 }
    pub fn c(&self, k: &str) -> C { self.cols.get(k).and_then(|v| v.first().copied()).unwrap_or([0.0; 3]) }
    pub fn cs(&self, k: &str) -> &[C] { self.cols.get(k).map(|v| v.as_slice()).unwrap_or(&[]) }
    pub fn s(&self, k: &str) -> &str { self.strs.get(k).map(|s| s.as_str()).unwrap_or("") }
    pub fn has(&self, k: &str) -> bool { self.nums.contains_key(k) }
}

/// Merge stored params with defaults; colours become rgb.
pub fn resolve(id: &str, params: &Value) -> P {
    let mut p = P::default();
    let Some(e) = effects().into_iter().find(|e| e.id == id) else { return p };
    for d in e.params {
        let key = d["key"].as_str().unwrap().to_string();
        let v = params.get(&key).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| d["default"].clone());
        match d["type"].as_str().unwrap() {
            "color" => { p.cols.insert(key, vec![hex_to_rgb(&v)]); }
            "colors" => {
                let arr = v.as_array().filter(|a| !a.is_empty()).cloned().unwrap_or_else(|| d["default"].as_array().unwrap().clone());
                p.cols.insert(key, arr.iter().map(hex_to_rgb).collect());
            }
            "range" => { p.nums.insert(key, v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0) as f32); }
            "toggle" => { p.nums.insert(key, if v.as_bool().unwrap_or(false) { 1.0 } else { 0.0 }); }
            _ => { p.strs.insert(key, v.as_str().unwrap_or("").to_string()); }
        }
    }
    p
}

// ------------------------------------------------------------------ inputs
#[derive(Clone)]
pub struct Audio { pub bands: Vec<f32>, pub level: f32, pub bass: f32, pub mid: f32, pub treble: f32, pub beat_id: u64 }
impl Default for Audio { fn default() -> Self { Audio { bands: vec![0.0; 16], level: 0.0, bass: 0.0, mid: 0.0, treble: 0.0, beat_id: 0 } } }
#[derive(Clone, Default)]
pub struct Screen { pub avg: C, pub cols: Vec<C> }

pub struct Ctx<'a> { pub t: f32, pub dt: f32, pub audio: &'a Audio, pub cpu: f32, pub screen: &'a Screen }

// ------------------------------------------------------------------ instances
struct Drop_ { x: f32, r: f32, c: C }
enum State { None, Twinkle { v: Vec<f32>, c: Vec<usize>, up: Vec<bool> }, Ripple { drops: Vec<Drop_> }, Pulse { ci: usize, last: u64, env: f32 }, Vu { lvl: f32, peak: f32, pt: f32 }, Screen { cur: Vec<Option<C>> } }

pub struct Instance { pub id: String, u: Vec<f32>, state: State, out: Vec<C>, rng: Rng }

impl Instance {
    pub fn new(id: &str, n: usize) -> Self {
        let id = if effects().iter().any(|e| e.id == id) { id } else { "static" };
        let u = (0..n).map(|i| if n <= 1 { 0.5 } else { i as f32 / (n - 1) as f32 }).collect();
        let state = match id {
            "twinkle" => State::Twinkle { v: vec![0.0; n], c: vec![0; n], up: vec![false; n] },
            "ripple" => State::Ripple { drops: vec![] },
            "audioPulse" => State::Pulse { ci: 0, last: 0, env: 0.0 },
            "audioVu" => State::Vu { lvl: 0.0, peak: 0.0, pt: 0.0 },
            "screenAmbient" => State::Screen { cur: vec![Some([0.0; 3]); n] },
            _ => State::None,
        };
        Instance { id: id.into(), u, state, out: vec![[0.0; 3]; n], rng: Rng::new() }
    }

    pub fn render(&mut self, ctx: &Ctx, p: &P) -> &[C] {
        let (t, dt) = (ctx.t, ctx.dt);
        let n = self.out.len();
        let u = &self.u;
        let out = &mut self.out;
        let fill = |out: &mut Vec<C>, c: C| out.iter_mut().for_each(|o| *o = c);
        match self.id.as_str() {
            "static" => fill(out, p.c("color")),
            "gradient" => {
                let off = t * spd(p.n("speed"), 0.15);
                for i in 0..n {
                    let x = if p.b("reverse") { 1.0 - u[i] } else { u[i] };
                    out[i] = if p.n("speed") > 0.0 { gradient(p.cs("colors"), x * 0.999 + off, true) } else { gradient(p.cs("colors"), x, false) };
                }
            }
            "segments" => {
                let cs = p.cs("colors"); let k = cs.len().max(1);
                for i in 0..n {
                    let mut x = (i as f32 + 0.5) / n as f32 * p.n("repeat").max(1.0) + p.n("rotate") / 100.0;
                    if p.b("reverse") { x = -x; }
                    let x = x.rem_euclid(1.0);
                    out[i] = if p.b("soft") { gradient(cs, x, true) } else { cs.get(((x * k as f32) as usize).min(k - 1)).copied().unwrap_or([0.0; 3]) };
                }
            }
            "breathing" => {
                let x = t * spd(p.n("speed"), 0.35);
                let k = (1.0 - (fract(x) * PI * 2.0).cos()) / 2.0;
                let cs = p.cs("colors");
                let c = cs[(x.floor() as usize) % cs.len().max(1)];
                let lo = p.n("floor") / 100.0;
                fill(out, scale(c, lo + (1.0 - lo) * k * k));
            }
            "spectrum" => fill(out, hsv(t * spd(p.n("speed"), 0.08), p.n("saturation") / 100.0, 1.0)),
            "strobe" => {
                let x = t * p.n("rate");
                let on = fract(x) < p.n("duty") / 100.0;
                let cs = p.cs("colors");
                fill(out, if on { cs[(x.floor() as usize) % cs.len().max(1)] } else { [0.0; 3] });
            }
            "rainbowWave" => {
                let sc = 2.2 - p.n("scale") / 50.0;
                let off = t * spd(p.n("speed"), 0.25) * if p.b("reverse") { -1.0 } else { 1.0 };
                for i in 0..n { out[i] = hsv(u[i] * sc - off, p.n("saturation") / 100.0, 1.0); }
            }
            "colorWave" => {
                let sc = 2.2 - p.n("scale") / 50.0;
                let off = t * spd(p.n("speed"), 0.25) * if p.b("reverse") { -1.0 } else { 1.0 };
                for i in 0..n { out[i] = gradient(p.cs("colors"), u[i] * sc - off, true); }
            }
            "plasma" => {
                let ts = t * spd(p.n("speed"), 0.6); let k = p.n("scale") / 10.0;
                for i in 0..n {
                    let x = u[i] * k;
                    let v = (x + ts).sin() + (x * 0.7 - ts * 1.3).sin() + (x * 1.9 + ts * 0.6).sin();
                    out[i] = hsv(v / 6.0 + ts * 0.05, p.n("saturation") / 100.0, 1.0);
                }
            }
            "aurora" => {
                let ts = t * spd(p.n("speed"), 0.12); let k = p.n("scale") / 12.0;
                for i in 0..n {
                    let c = fbm(u[i] * k, ts);
                    let b = c01(fbm(u[i] * k * 1.7 + 30.0, ts * 1.6) * 1.8 - 0.35);
                    out[i] = scale(gradient(p.cs("colors"), c * 1.6 - 0.2, false), 0.15 + 0.85 * b);
                }
            }
            "fire" => {
                let pal: Vec<C> = match p.s("palette") {
                    "blue" => ["#000000", "#000040", "#0030ff", "#00a0ff", "#80e0ff", "#ffffff"],
                    "green" => ["#000000", "#002000", "#00a020", "#40ff40", "#c0ff80", "#ffffff"],
                    "purple" => ["#000000", "#200030", "#8000ff", "#ff00c0", "#ff80ff", "#ffffff"],
                    _ => ["#000000", "#600000", "#ff2000", "#ff8000", "#ffd040", "#ffffc0"],
                }.iter().map(|h| hex_to_rgb(&json!(h))).collect();
                let ts = t * spd(p.n("speed"), 1.4); let k = p.n("intensity") / 100.0;
                for i in 0..n {
                    let nz = fbm(u[i] * 9.0, ts) * 0.75 + noise2(u[i] * 23.0 + 7.0, ts * 2.3) * 0.25;
                    out[i] = gradient(&pal, c01(nz.powf(1.6 - k) * (0.6 + k * 0.6)), false);
                }
            }
            "ocean" => {
                let ts = t * spd(p.n("speed"), 0.4);
                for i in 0..n {
                    let w = ((u[i] * 7.0 - ts * 2.0).sin() + (u[i] * 13.0 + ts * 1.3).sin()) / 4.0 + 0.5;
                    out[i] = gradient(p.cs("colors"), c01(w * 0.7 + fbm(u[i] * 5.0, ts) * 0.4), false);
                }
            }
            "twinkle" => {
                if let State::Twinkle { v, c, up } = &mut self.state {
                    let bg = p.c("background"); let cs = p.cs("colors");
                    let fade = dt * spd(p.n("speed"), 1.6);
                    for i in 0..n {
                        if up[i] { v[i] += fade * 3.0; if v[i] >= 1.0 { v[i] = 1.0; up[i] = false; } } else { v[i] = (v[i] - fade).max(0.0); }
                        if v[i] == 0.0 && self.rng.f() < (p.n("density") / 100.0) * dt * spd(p.n("speed"), 1.2) { up[i] = true; c[i] = (self.rng.f() * cs.len() as f32) as usize; }
                        out[i] = mix(bg, cs[c[i] % cs.len().max(1)], v[i]);
                    }
                }
            }
            "ripple" => {
                if let State::Ripple { drops } = &mut self.state {
                    let sp = spd(p.n("speed"), 0.5); let cs = p.cs("colors");
                    if self.rng.f() < (p.n("density") / 100.0) * dt * 4.0 && drops.len() < 12 {
                        let x = self.rng.f(); let ci = (self.rng.f() * cs.len() as f32) as usize;
                        drops.push(Drop_ { x, r: 0.0, c: cs[ci.min(cs.len() - 1)] });
                    }
                    for d in drops.iter_mut() { d.r += dt * sp; }
                    drops.retain(|d| d.r < 0.6);
                    for i in 0..n {
                        let mut c = p.c("background");
                        for d in drops.iter() {
                            let dist = ((u[i] - d.x).abs() - d.r).abs();
                            let k = c01(1.0 - dist * 14.0) * (1.0 - d.r / 0.6);
                            if k > 0.0 { c = mix(c, d.c, k); }
                        }
                        out[i] = c;
                    }
                }
            }
            "comet" => {
                let x = t * spd(p.n("speed"), 0.45);
                let bounce = p.b("bounce");
                let head = if bounce { 1.0 - (fract(x / 2.0) * 2.0 - 1.0).abs() } else { fract(x) };
                let dir = if bounce && fract(x / 2.0) >= 0.5 { -1.0 } else { 1.0 };
                let col = if p.b("rainbow") { hsv(t * 0.1, 1.0, 1.0) } else { p.c("color") };
                let tail = p.n("tail") / 100.0;
                for i in 0..n {
                    let mut d = (head - u[i]) * dir;
                    if !bounce { d = fract(d); }
                    let k = if d >= 0.0 && d <= tail { (1.0 - d / tail).powi(2) } else { 0.0 };
                    out[i] = mix(p.c("background"), col, k);
                }
            }
            "marquee" => {
                let cs = p.cs("colors"); let len = cs.len().max(1) as i64;
                let segs = 1.0 + (100.0 - p.n("size")) / 8.0;
                let off = t * spd(p.n("speed"), 0.3) * if p.b("reverse") { -1.0 } else { 1.0 };
                for i in 0..n {
                    let k = (fract(u[i] - off) * segs * len as f32).floor() as i64;
                    out[i] = cs[(((k % len) + len) % len) as usize];
                }
            }
            "police" => {
                let x = fract(t * spd(p.n("speed"), 1.2));
                let side = if x < 0.5 { 0 } else { 1 }; let ph = fract(x * 2.0);
                let on = ph < 0.15 || (ph > 0.25 && ph < 0.4);
                for i in 0..n {
                    let mine = (if u[i] < 0.5 { 0 } else { 1 }) == side;
                    out[i] = if on && mine { if side == 1 { p.c("b") } else { p.c("a") } } else { [0.0; 3] };
                }
            }
            "heartbeat" => {
                let x = fract(t * p.n("bpm") / 60.0);
                let k = (-((x - 0.08) * 22.0).powi(2)).exp().max(0.7 * (-((x - 0.3) * 22.0).powi(2)).exp());
                fill(out, scale(p.c("color"), 0.04 + 0.96 * k));
            }
            "audioSpectrum" => {
                let bands = &ctx.audio.bands; let nb = bands.len(); let g = p.n("sensitivity") / 35.0;
                for i in 0..n {
                    let x = if p.b("mirror") { (u[i] - 0.5).abs() * 2.0 } else { u[i] };
                    let f = x * (nb as f32 - 1.0); let j = f.floor() as usize;
                    let a = bands.get(j).copied().unwrap_or(0.0); let b = bands.get((j + 1).min(nb - 1)).copied().unwrap_or(0.0);
                    let v = c01(lerp(a, b, f - j as f32) * g);
                    out[i] = mix(p.c("background"), gradient(p.cs("colors"), x, false), v);
                }
            }
            "audioPulse" => {
                if let State::Pulse { ci, last, env } = &mut self.state {
                    let a = ctx.audio;
                    let src = match p.s("band") { "mid" => a.mid, "treble" => a.treble, "level" => a.level, _ => a.bass };
                    let v = c01(src * p.n("sensitivity") / 35.0);
                    *env = v.max(*env - dt * 2.5);
                    let cs = p.cs("colors");
                    if a.beat_id != *last { *last = a.beat_id; *ci = (*ci + 1) % cs.len().max(1); }
                    let lo = p.n("floor") / 100.0;
                    let c = scale(cs[*ci % cs.len().max(1)], lo + (1.0 - lo) * *env);
                    fill(out, c);
                }
            }
            "audioVu" => {
                if let State::Vu { lvl, peak, pt } = &mut self.state {
                    let v = c01(ctx.audio.level * p.n("sensitivity") / 30.0);
                    *lvl = if v > *lvl { v } else { v.max(*lvl - dt * 1.5) };
                    if *lvl >= *peak { *peak = *lvl; *pt = 0.4; } else { *pt -= dt; if *pt < 0.0 { *peak = (*peak - dt * 0.6).max(0.0); } }
                    for i in 0..n {
                        let x = if p.b("mirror") { (((i as f32 + 0.5) / n as f32) - 0.5).abs() * 2.0 } else { (i as f32 + 0.5) / n as f32 };
                        let on = x <= *lvl; let pk = (x - *peak).abs() < 1.0 / n as f32;
                        out[i] = if on || pk { gradient(p.cs("colors"), x, false) } else { p.c("background") };
                    }
                }
            }
            "cpuLoad" => {
                let cpu = ctx.cpu;
                // Colours fixed at set load levels, blended in between.
                let mut stops = [(p.n("lowAt") / 100.0, p.c("low")), (p.n("midAt") / 100.0, p.c("mid")), (p.n("highAt") / 100.0, p.c("high"))];
                stops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                let at = |x: f32| -> C {
                    if x <= stops[0].0 { return stops[0].1; }
                    for w in stops.windows(2) { if x <= w[1].0 { let span = (w[1].0 - w[0].0).max(1e-4); return mix(w[0].1, w[1].1, (x - w[0].0) / span); } }
                    stops[2].1
                };
                if p.s("style") == "meter" { for i in 0..n { out[i] = if u[i] <= cpu { at(u[i]) } else { p.c("background") }; } }
                else { fill(out, at(cpu)); }
            }
            "screenAmbient" => {
                if let State::Screen { cur } = &mut self.state {
                    let cols = &ctx.screen.cols; let nc = cols.len();
                    let a = 1.0 - (p.n("smoothing") / 100.0).powf(dt * 30.0);
                    for i in 0..n {
                        let c = if p.s("mode") == "average" || nc == 0 { ctx.screen.avg } else { cols[((u[i] * nc as f32).floor() as usize).min(nc - 1)] };
                        let m = (c[0] + c[1] + c[2]) / 3.0; let k = 1.0 + p.n("saturation") / 40.0;
                        let c = [clamp(m + (c[0] - m) * k, 0.0, 255.0), clamp(m + (c[1] - m) * k, 0.0, 255.0), clamp(m + (c[2] - m) * k, 0.0, 255.0)];
                        let prev = cur[i].unwrap_or(c);
                        let nv = mix(prev, c, a);
                        cur[i] = Some(nv);
                        out[i] = nv;
                    }
                }
            }
            _ => fill(out, [0.0; 3]),
        }
        &self.out
    }
}
