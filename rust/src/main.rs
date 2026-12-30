// SiR RGB Commander: one app for every RGB device in the PC, with built-in drivers.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod applog;
mod apps;
mod audio;
mod automation;
mod device;
mod drivers;
mod effects;
mod engine;
mod events;
mod hardware;
mod screen;
mod platform;
mod store;
mod ui;
mod updater;

use device::{Detected, Host};
use engine::{close_hosts, Engine};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use store::Store;

pub struct Core {
    pub store: Store,
    pub engine: Engine,
    audio_state: Value,
    hotkey_failures: Vec<String>,
    update: Option<Value>,
    tray_sig: String,
}

static CORE: OnceLock<Arc<Mutex<Core>>> = OnceLock::new();
/// The open window's context; None while the app waits in the tray with no window.
pub static UI_CTX: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);
pub fn ui_ctx() -> Option<eframe::egui::Context> { UI_CTX.lock().unwrap_or_else(|e| e.into_inner()).clone() }
/// Events for the window (state, status, toasts ...), drained by the UI every frame.
pub static EVENTS: Mutex<Vec<(String, Value)>> = Mutex::new(Vec::new());
/// Latest LED colours for the live preview (only kept while the window is visible).
pub static FRAME: Mutex<Option<Value>> = Mutex::new(None);
pub static AUDIO_LEVEL: Mutex<f32> = Mutex::new(0.0);
/// The tray menu to show; the UI thread (which owns the tray icon) rebuilds it.
pub static TRAY_WANT: Mutex<Option<TrayWant>> = Mutex::new(None);
/// Hotkeys need registering again (the UI thread owns the hotkey manager).
pub static HOTKEYS_DIRTY: AtomicBool = AtomicBool::new(true);
pub static HOTKEYS_SUSPENDED: AtomicBool = AtomicBool::new(false);
static HID: OnceLock<Mutex<Option<hidapi::HidApi>>> = OnceLock::new();
static AUDIO: OnceLock<audio::AudioCtl> = OnceLock::new();
static QUITTING: AtomicBool = AtomicBool::new(false);
static CONNECTING: AtomicBool = AtomicBool::new(false);
static LOCKED: AtomicBool = AtomicBool::new(false);
static DISPLAY_OFF: AtomicBool = AtomicBool::new(false);
static ASLEEP: AtomicBool = AtomicBool::new(false);
static RESCAN_PENDING: AtomicBool = AtomicBool::new(false);
static AUTO_STATUS: Mutex<Option<Value>> = Mutex::new(None);
static SCHED_OFF: AtomicBool = AtomicBool::new(false);
static GAMING_FPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static CONNECTED_AT: Mutex<Option<Instant>> = Mutex::new(None);
static SCREEN_ON: AtomicBool = AtomicBool::new(false);
static VISIBLE: AtomicBool = AtomicBool::new(true);

pub fn core() -> MutexGuard<'static, Core> { CORE.get().unwrap().lock().unwrap_or_else(|e| e.into_inner()) }
fn repaint() { if let Some(c) = ui_ctx() { c.request_repaint(); } ui::wake_desktop(); }
fn emit(ch: &str, v: Value) {
    match ch {
        "frame" => *FRAME.lock().unwrap_or_else(|e| e.into_inner()) = Some(v),
        "audioLevel" => *AUDIO_LEVEL.lock().unwrap_or_else(|e| e.into_inner()) = v.as_f64().unwrap_or(0.0) as f32,
        _ => {
            let mut q = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
            // Only the newest state / status matters.
            if ch == "state" || ch == "status" { q.retain(|(c, _)| c != ch); }
            q.push((ch.to_string(), v));
        }
    }
    repaint();
}
pub fn toast(text: &str, kind: Option<&str>) { emit("toast", json!({ "text": text, "kind": kind })); }

// ---------------------------------------------------------------- state
pub fn full_state(c: &Core) -> Value {
    let summaries: serde_json::Map<String, Value> = c.store.profiles().iter().map(|(n, p)| (n.clone(), json!({ "global": p["global"], "brightness": p["brightness"], "span": p["span"], "devices": p["devices"] }))).collect();
    json!({
        "settings": c.store.settings(), "activeProfile": c.store.active(), "profiles": c.store.profile_names(), "profile": c.store.profile(),
        "status": c.engine.status, "audio": c.audio_state, "keybinds": c.store.keybinds(), "defaultKeybinds": store::default_keybinds(),
        "hotkeyFailures": c.hotkey_failures, "devices": preview_devices().unwrap_or_else(|| c.engine.summary()), "battery": preview_battery().unwrap_or_else(|| c.engine.batteries()), "summaries": summaries, "version": env!("CARGO_PKG_VERSION"),
    })
}

fn push_state() {
    let (st, tray) = { let mut c = core(); let st = full_state(&c); let t = tray_wanted(&mut c); (st, t) };
    emit("state", st);
    if let Some(t) = tray { build_tray_menu(t); }
}

fn activate_profile(name: &str) {
    { let mut c = core(); let Core { store, engine, .. } = &mut *c; if !store.set_active(name) { return; } engine.apply_modes(store, true); }
    push_state();
    toast(&format!("Profile: {name}"), None);
}
fn set_power(on: bool) { { let mut c = core(); c.store.set_settings(&json!({ "power": on })); let Core { store, engine, .. } = &mut *c; engine.apply_modes(store, true); } push_state(); }
fn set_brightness(b: i64) { { let mut c = core(); c.store.profile_mut()["brightness"] = json!(b.clamp(0, 100)); c.store.save(); } push_state(); }
fn cycle_profile(d: i64) {
    let next = { let c = core(); let n = c.store.profile_names(); let i = n.iter().position(|x| *x == c.store.active()).unwrap_or(0) as i64; let l = n.len() as i64; n[((i + d + l) % l) as usize].clone() };
    activate_profile(&next);
}

// ---------------------------------------------------------------- devices
/// Closes the current devices and runs every driver's detection on a background thread.
fn connect() {
    if CONNECTING.swap(true, Ordering::SeqCst) { return; }
    { let mut c = core(); c.engine.status["connecting"] = json!(true); c.engine.status["error"] = json!(""); emit("status", c.engine.status.clone()); }
    std::thread::spawn(|| {
        let old = core().engine.take_hosts();
        close_hosts(old);
        let net = net_config();
        let (hosts, errors) = detect_all(net);
        let n: usize = hosts.iter().map(|h| h.infos.len()).sum();
        applog::log(&format!("devices: {n} connected{}", if errors.is_empty() { String::new() } else { format!("; errors: {}", errors.join(" | ")) }));
        { let mut c = core(); let Core { store, engine, .. } = &mut *c; engine.install(store, hosts, errors); emit("status", engine.status.clone()); }
        *CONNECTED_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        CONNECTING.store(false, Ordering::SeqCst);
        push_state();
    });
}

fn net_hosts(s: &Value) -> Vec<String> { s["networkHosts"].as_str().unwrap_or("").split([',', ' ', ';']).map(|h| h.trim().to_string()).filter(|h| !h.is_empty()).collect() }
fn net_paired(s: &Value) -> Vec<drivers::Paired> {
    s["networkPaired"].as_array().map(|a| a.iter().filter_map(|p| Some(drivers::Paired { ip: p["ip"].as_str()?.into(), kind: p["kind"].as_str()?.into(), token: p["token"].as_str()?.into() })).collect()).unwrap_or_default()
}
fn net_config() -> Option<drivers::NetCfg> {
    let c = core();
    if !c.store.setting_bool("networkLights") { return None; }
    let s = c.store.settings();
    Some(drivers::NetCfg { hosts: net_hosts(s), paired: net_paired(s) })
}

fn detect_all(net: Option<drivers::NetCfg>) -> (Vec<Host>, Vec<String>) {
    let lock = HID.get_or_init(|| Mutex::new(None));
    let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() { *g = hidapi::HidApi::new().ok(); } else if let Some(h) = g.as_mut() { let _ = h.refresh_devices(); }
    let mut errors = vec![];
    let Some(hid) = g.as_ref() else { return (vec![], vec!["USB HID could not be opened".into()]) };
    let ctx = drivers::Ctx { hid, board_name: drivers::board_name(), net };
    let mut hosts = vec![];
    // Every driver probes its own buses; they run side by side so one slow bus doesn't hold up the rest.
    let results: Vec<(&str, Vec<Detected>)> = std::thread::scope(|s| {
        let skip = std::env::var("SIRGB_SKIP").unwrap_or_default();
        let handles: Vec<_> = drivers::DRIVERS.iter().filter(|(n, _)| skip.is_empty() || !skip.split(',').any(|k| n.contains(k))).map(|(name, f)| { let ctx = &ctx; (*name, s.spawn(move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(ctx))))) }).collect();
        handles.into_iter().map(|(n, h)| (n, match h.join() { Ok(Ok(v)) => v, _ => vec![Detected::Err(format!("{n}: driver crashed during detection"))] })).collect()
    });
    for (name, found) in results {
        let mut devs = vec![];
        for d in found { match d { Detected::Ok(d) => devs.push(d), Detected::Err(e) => errors.push(e) } }
        hosts.push(Host::start(name, devs));
    }
    (hosts, errors)
}

// ---------------------------------------------------------------- Windows events
/// Lights go dark while the PC is locked, the display is off or the PC sleeps (when that option is on).
fn update_blank() {
    let mut c = core();
    let want = SCHED_OFF.load(Ordering::SeqCst) || (c.store.setting_bool("offWhenAway") && (LOCKED.load(Ordering::SeqCst) || DISPLAY_OFF.load(Ordering::SeqCst) || ASLEEP.load(Ordering::SeqCst)));
    if c.engine.blank != want {
        c.engine.blank = want;
        let Core { store, engine, .. } = &mut *c;
        engine.apply_modes(store, false);
    }
}

/// Rescans shortly after a supported device is plugged in or removed, or after the PC wakes up.
fn schedule_rescan(delay: Duration, why: &str) {
    if !core().store.setting_bool("autoReconnect") || RESCAN_PENDING.swap(true, Ordering::SeqCst) { return; }
    // A device that keeps dropping off and coming back (or that resets when it is set up) must not cause a
    // rescan loop: each rescan re-initialises every controller, which shows as a flicker.
    if why.starts_with("device") {
        static RECENT: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
        let mut r = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        r.retain(|t| t.elapsed() < Duration::from_secs(120));
        if r.len() >= 3 {
            RESCAN_PENDING.store(false, Ordering::SeqCst);
            applog::log(&format!("rescan skipped ({why}): 3 device rescans in the last 2 minutes"));
            return;
        }
        r.push(Instant::now());
    }
    applog::log(&format!("rescan scheduled: {why}"));
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        RESCAN_PENDING.store(false, Ordering::SeqCst);
        connect();
    });
}

/// Vendors of the devices the built-in drivers handle; other HID devices coming and going are ignored.
const DRIVER_VIDS: [&str; 23] = ["VID_0B05", "VID_046D", "VID_264A", "VID_03F0", "VID_1B1C", "VID_0951", "VID_1E71", "VID_048D", "VID_0414", "VID_2516", "VID_0CF2", "VID_0416", "VID_26CE", "VID_16D2", "VID_16D5", "VID_3061", "VID_1532", "VID_1038", "VID_31E3", "VID_1E7D", "VID_03EB", "VID_04D9", "VID_0C45"];

fn on_event(e: events::Event) {
    use events::Event::*;
    match e {
        Locked(l) => { LOCKED.store(l, Ordering::SeqCst); update_blank(); }
        DisplayOn(on) => { DISPLAY_OFF.store(!on, Ordering::SeqCst); update_blank(); }
        Suspending => {
            applog::log("PC going to sleep");
            ASLEEP.store(true, Ordering::SeqCst); update_blank();
            std::thread::sleep(Duration::from_millis(400)); // let the off frame reach the devices
        }
        Resumed => {
            applog::log("PC woke up");
            ASLEEP.store(false, Ordering::SeqCst); update_blank();
            // Devices may have been reset while asleep: reconnect and re-apply the lighting.
            schedule_rescan(Duration::from_secs(4), "resume from sleep");
        }
        Device { arrived, name } => {
            let up = name.to_uppercase();
            if !DRIVER_VIDS.iter().any(|v| up.contains(v)) { return; }
            // Opening devices during a scan can make some of them re-announce themselves: ignore that.
            let recent = CONNECTED_AT.lock().unwrap_or_else(|e| e.into_inner()).map(|t| t.elapsed() < Duration::from_secs(4)).unwrap_or(false);
            if CONNECTING.load(Ordering::SeqCst) || recent { return; }
            schedule_rescan(Duration::from_millis(2500), &format!("device {} {}", if arrived { "added" } else { "removed" }, name));
        }
    }
}

// ---------------------------------------------------------------- automation
/// Every 3 s: switches to a game's profile while it runs (then back), applies the schedule, and lowers the
/// frame rate while a fullscreen app is in front. One process snapshot and a few window calls per check.
fn automation_loop() {
    std::thread::Builder::new().name("automation".into()).spawn(|| {
        // (profile we switched to, profile to return to)
        let mut overridden: Option<(String, String)> = None;
        let mut reason = String::new();
        loop {
            let (rules, sched, gaming_fps, names) = {
                let c = core();
                let st = c.store.settings();
                (st.get("appProfiles").cloned().unwrap_or(json!([])), st.clone(), st.get("gamingFps").and_then(|v| v.as_u64()).unwrap_or(0), c.store.profile_names())
            };
            // Game / app profiles: the first rule whose app is running wins.
            let rules: Vec<(String, String)> = rules.as_array().map(|a| a.iter().filter(|r| r.get("enabled") != Some(&json!(false))).filter_map(|r| Some((automation::exe_key(r.get("exe")?.as_str()?), r.get("profile")?.as_str()?.to_string()))).filter(|(e, p)| !e.is_empty() && names.contains(p)).collect()).unwrap_or_default();
            let running = if rules.is_empty() { Default::default() } else { automation::running_exes() };
            let mut want: Option<(String, String)> = rules.iter().find(|(e, _)| running.contains(e)).map(|(e, p)| (p.clone(), format!("{e} is running")));
            // Schedule
            let on = sched.get("scheduleOn").and_then(|v| v.as_bool()).unwrap_or(false);
            let from = sched.get("scheduleFrom").and_then(|v| v.as_str()).and_then(automation::parse_hhmm);
            let to = sched.get("scheduleTo").and_then(|v| v.as_str()).and_then(automation::parse_hhmm);
            let days: Vec<u32> = sched.get("scheduleDays").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|d| d.as_u64().map(|d| d as u32)).collect()).unwrap_or_default();
            let active = on && matches!((from, to), (Some(f), Some(t)) if automation::schedule_active(automation::local_minutes(), automation::local_weekday(), f, t, &days));
            // Fill in the exe path of typed-in apps once they run, so the Games page can show their icon.
            if let Some(arr) = core().store.settings().get("appProfiles").and_then(|v| v.as_array()).cloned() {
                let mut changed = false;
                let arr: Vec<Value> = arr.into_iter().map(|mut r| {
                    let exe = automation::exe_key(r.get("exe").and_then(|v| v.as_str()).unwrap_or(""));
                    if r.get("path").and_then(|v| v.as_str()).unwrap_or("").is_empty() && running.contains(&exe) {
                        if let Some(path) = apps::find_running(&exe) { r["name"] = json!(apps::friendly_name(&path)); r["path"] = json!(path); changed = true; }
                    }
                    r
                }).collect();
                if changed { core().store.set_settings(&json!({ "appProfiles": arr })); push_state(); }
            }
            let action = sched.get("scheduleAction").and_then(|v| v.as_str()).unwrap_or("dim").to_string();
            if active && action == "profile" && want.is_none() {
                if let Some(p) = sched.get("scheduleProfile").and_then(|v| v.as_str()).filter(|p| names.iter().any(|n| n == p)) { want = Some((p.to_string(), "scheduled".into())); }
            }
            let cap = if active && action == "dim" { sched.get("scheduleBrightness").and_then(|v| v.as_f64()).unwrap_or(20.0).clamp(0.0, 100.0) as f32 / 100.0 } else { 1.0 };
            { let mut c = core(); if (c.engine.cap - cap).abs() > 0.001 { c.engine.cap = cap; c.engine.invalidate(); } }
            let off = active && action == "off";
            if SCHED_OFF.swap(off, Ordering::SeqCst) != off { applog::log(&format!("schedule: lights {}", if off { "off" } else { "back on" })); update_blank(); }
            // Profile override
            let current = core().store.active().to_string();
            match (&want, &overridden) {
                (Some((p, why)), None) => {
                    if &current != p { applog::log(&format!("profile {p}: {why}")); activate_profile(p); }
                    overridden = Some((p.clone(), current)); reason = why.clone();
                }
                (Some((p, why)), Some((cur, prev))) if p != cur => {
                    if &current == cur { applog::log(&format!("profile {p}: {why}")); activate_profile(p); }
                    overridden = Some((p.clone(), prev.clone())); reason = why.clone();
                }
                (None, Some((cur, prev))) => {
                    // Go back, unless the profile was changed by hand in the meantime.
                    if &current == cur && names.contains(prev) && prev != cur { applog::log(&format!("profile {prev}: back from {reason}")); activate_profile(prev); }
                    overridden = None;
                }
                _ => {}
            }
            // Gaming mode
            let fullscreen = automation::fullscreen_app_in_front();
            let g = if gaming_fps > 0 && fullscreen { gaming_fps } else { 0 };
            *AUTO_STATUS.lock().unwrap_or_else(|e| e.into_inner()) = Some(json!({
                "running": rules.iter().filter(|(e, _)| running.contains(e)).map(|(e, _)| e.clone()).collect::<Vec<_>>(),
                "override": overridden.as_ref().map(|(p, _)| json!({ "profile": p, "reason": reason })),
                "fullscreen": fullscreen, "gamingFps": g, "schedule": active, "scheduleAction": action,
            }));
            if GAMING_FPS.swap(g, Ordering::Relaxed) != g { applog::log(&if g > 0 { format!("gaming mode: fullscreen app, {g} fps") } else { "gaming mode: off".into() }); }
            std::thread::sleep(Duration::from_secs(3));
        }
    }).expect("spawn automation");
}

// ---------------------------------------------------------------- engine loop + inputs
fn engine_loop() {
    std::thread::Builder::new().name("engine".into()).spawn(|| {
        let mut next = Instant::now();
        let mut diag = Instant::now();
        let (mut bat_check, mut bat_last, mut warned) = (Instant::now(), Value::Null, std::collections::HashSet::<String>::new());
        loop {
            let (out, fps) = {
                let mut c = core();
                let fps = c.store.settings().get("fps").and_then(|v| v.as_u64()).unwrap_or(30).clamp(5, 60);
                let Core { store, engine, .. } = &mut *c;
                let out = engine.tick(store);
                store.flush(false);
                let st = if out.status { Some(engine.status.clone()) } else { None };
                (( out, st ), fps)
            };
            let (out, st) = out;
            if let Some(s) = st { emit("status", s); }
            if let Some(f) = out.frame { if VISIBLE.load(Ordering::Relaxed) { emit("frame", f); } }
            if let Some(n) = out.needs { set_needs(n); }
            if diag.elapsed() >= Duration::from_secs(10) { diag = Instant::now(); write_diagnostics(); }
            if bat_check.elapsed() >= Duration::from_secs(5) && !preview_only() {
                bat_check = Instant::now();
                let b = core().engine.batteries();
                if b != bat_last {
                    // Warn once when a wireless device drops to 15 % without a charger; again only after it has charged.
                    if let Some(o) = b.as_object() { for (k, v) in o {
                        let (p, ch) = (v["percent"].as_u64().unwrap_or(100), v["charging"] == json!(true));
                        if p <= 15 && !ch { if warned.insert(k.clone()) { toast(&format!("{} battery is low ({p}%)", v["name"].as_str().unwrap_or("Device")), None); } }
                        else if p > 25 || ch { warned.remove(k); }
                    } }
                    bat_last = b.clone();
                    emit("battery", b);
                }
            }
            let g = GAMING_FPS.load(Ordering::Relaxed);
            let fps = if out.idle { 4 } else if g > 0 { fps.min(g) } else { fps };
            next += Duration::from_micros(1_000_000 / fps);
            let now = Instant::now();
            if next > now { std::thread::sleep(next - now); } else { next = now; }
        }
    }).expect("spawn engine");
}

fn set_needs(n: engine::Needs) {
    if let Some(a) = AUDIO.get() {
        if n.audio { let dev = core().store.settings().get("audioDevice").and_then(|v| v.as_str()).unwrap_or("default-output").to_string(); a.send(audio::Cmd::Start(dev)); }
        else { a.send(audio::Cmd::Stop); }
    }
    if n.screen && !SCREEN_ON.swap(true, Ordering::SeqCst) {
        std::thread::spawn(|| {
            while core().engine.needs.screen {
                if let Some(s) = screen::sample() { core().engine.screen = s; }
                std::thread::sleep(Duration::from_millis(66));
            }
            SCREEN_ON.store(false, Ordering::SeqCst);
        });
    }
}

fn start_audio() {
    let mut last_level = Instant::now();
    let ctl = audio::AudioCtl::start(move |e| match e {
        audio::Event::Audio(a) => {
            let lvl = a.level;
            core().engine.audio = a;
            if last_level.elapsed() > Duration::from_millis(50) { last_level = Instant::now(); emit("audioLevel", json!(lvl)); }
        }
        audio::Event::State(s) => {
            if let Some(err) = s.get("error").and_then(|v| v.as_str()) { toast(&format!("Audio capture: {err}"), Some("error")); }
            core().audio_state = s.clone();
            emit("audioState", s);
        }
    });
    ctl.send(audio::Cmd::Gain(core().store.settings().get("audioGain").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32 / 100.0));
    let _ = AUDIO.set(ctl);
}

fn write_diagnostics() {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    static PREV: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
    let z = || FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut a, mut b, mut k, mut u) = (z(), z(), z(), z());
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u); }
    let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
    let cpu100ns = f(k) + f(u);
    let mut p = PREV.lock().unwrap();
    let pct = p.map(|(c, t)| (cpu100ns - c) as f64 / 10_000.0 / t.elapsed().as_millis().max(1) as f64 * 100.0).unwrap_or(0.0);
    *p = Some((cpu100ns, Instant::now()));
    let (d, dir) = { let c = core(); (json!({ "at": hardware::chrono_now(), "visible": VISIBLE.load(Ordering::Relaxed), "processCpuPctOfOneCore": (pct * 10.0).round() / 10.0, "fps": c.engine.status["fps"], "drivers": c.engine.stats() }), c.store.dir.clone()) };
    let _ = std::fs::write(dir.join("diagnostics.json"), serde_json::to_string_pretty(&d).unwrap_or_default());
}

// ---------------------------------------------------------------- hotkeys
/// What each global hotkey does.
pub fn hotkey_action(action: &str, digit: usize) {
    match action {
        "power" => { let p = core().store.setting_bool("power"); set_power(!p); }
        "brightUp" => { let b = core().store.profile()["brightness"].as_i64().unwrap_or(100); set_brightness(b + 10); }
        "brightDown" => { let b = core().store.profile()["brightness"].as_i64().unwrap_or(100); set_brightness(b - 10); }
        "nextProfile" => cycle_profile(1),
        "prevProfile" => cycle_profile(-1),
        "profileDigits" => { let n = core().store.profile_names().get(digit.saturating_sub(1)).cloned(); if let Some(n) = n { activate_profile(&n); } }
        _ => {}
    }
}
/// (action, accelerator, digit) for every shortcut that should be registered now.
pub fn hotkey_bindings() -> Vec<(String, String, usize)> {
    // Preview only: SIRGB_PREVIEW_HOTKEY=<keys> registers one test hotkey (it raises brightness).
    if preview_only() { return std::env::var("SIRGB_PREVIEW_HOTKEY").map(|k| vec![("brightUp".to_string(), k, 0)]).unwrap_or_default(); }
    let (on, k) = { let c = core(); (c.store.setting_bool("hotkeys"), c.store.keybinds()) };
    if !on || HOTKEYS_SUSPENDED.load(Ordering::SeqCst) { return vec![]; }
    let s = |key: &str| k.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut out: Vec<(String, String, usize)> = ["power", "brightUp", "brightDown", "nextProfile", "prevProfile"].iter().map(|a| (a.to_string(), s(a), 0)).filter(|b| !b.1.is_empty()).collect();
    let digits = s("profileDigits");
    if !digits.is_empty() { for i in 1..=9usize { out.push(("profileDigits".into(), format!("{digits}+{i}"), i)); } }
    out
}
pub fn set_hotkey_failures(f: Vec<String>) {
    let changed = { let mut c = core(); let ch = c.hotkey_failures != f; c.hotkey_failures = f; ch };
    if changed { push_state(); }
}
fn register_hotkeys() { HOTKEYS_DIRTY.store(true, Ordering::SeqCst); repaint(); }

// ---------------------------------------------------------------- tray
pub struct TrayWant { pub power: bool, pub active: String, pub names: Vec<String>, pub brightness: i64 }
fn tray_wanted(c: &mut Core) -> Option<TrayWant> {
    let w = TrayWant { power: c.store.setting_bool("power"), active: c.store.active(), names: c.store.profile_names(), brightness: c.store.profile()["brightness"].as_i64().unwrap_or(100) };
    let sig = format!("{}|{}|{:?}|{}", w.power, w.active, w.names, w.brightness);
    if sig == c.tray_sig { return None; }
    c.tray_sig = sig;
    Some(w)
}
fn build_tray_menu(w: TrayWant) { *TRAY_WANT.lock().unwrap_or_else(|e| e.into_inner()) = Some(w); repaint(); }
pub fn on_menu(id: &str) {
    match id {
        "power" => { let p = core().store.setting_bool("power"); set_power(!p); }
        "open" => show_window(),
        "quit" => quit(),
        _ if id.starts_with("profile:") => activate_profile(&id["profile:".len()..]),
        _ if id.starts_with("bright:") => set_brightness(id["bright:".len()..].parse().unwrap_or(100)),
        _ => {}
    }
}

// ---------------------------------------------------------------- window
pub fn set_visible(v: bool) {
    if VISIBLE.swap(v, Ordering::SeqCst) != v { core().engine.preview = v; if !v { *FRAME.lock().unwrap_or_else(|e| e.into_inner()) = None; } }
}
/// Shows and focuses the window (tray "Open", a second launch).
pub fn show_window() { if !ui::open_window() { emit("win:show", json!(true)); repaint(); } }

pub fn quit() {
    if QUITTING.swap(true, Ordering::SeqCst) { return; }
    if let Some(a) = AUDIO.get() { a.send(audio::Cmd::Stop); }
    let hosts = {
        let mut c = core();
        c.store.flush(true);
        let mode = c.store.settings().get("onExit").and_then(|v| v.as_str()).unwrap_or("keep").to_string();
        let Core { store, engine, .. } = &mut *c;
        engine.exit_lights(store, &mode);
        engine.take_hosts()
    };
    std::thread::sleep(Duration::from_millis(150));
    close_hosts(hosts);
    match ui_ctx() {
        Some(c) => { c.send_viewport_cmd(eframe::egui::ViewportCommand::Close); c.request_repaint(); std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(3)); std::process::exit(0) }); }
        None => std::process::exit(0),
    }
}
pub fn quitting() -> bool { QUITTING.load(Ordering::SeqCst) }

fn apply_login_item() {
    let (on, hidden) = { let c = core(); (c.store.setting_bool("launchAtLogin"), c.store.setting_bool("startMinimized")) };
    let key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    if on {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let val = format!("\"{exe}\"{}", if hidden { " --hidden" } else { "" });
        let _ = drivers::hidden_command("reg.exe").args(["add", key, "/v", "SiR.RGBCommander", "/t", "REG_SZ", "/d", &val, "/f"]).output();
    } else {
        let _ = drivers::hidden_command("reg.exe").args(["delete", key, "/v", "SiR.RGBCommander", "/f"]).output();
    }
}

fn shell_open(target: &str) {
    use std::os::windows::ffi::OsStrExt;
    let w = |s: &str| std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, file) = (w("open"), w(target));
    unsafe { windows_sys::Win32::UI::Shell::ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1); }
}

// ---------------------------------------------------------------- IPC (same channels as the 1.x app)
fn merge(target: &mut Value, patch: &Value) {
    if !target.is_object() { *target = json!({}); }
    if let (Some(t), Some(p)) = (target.as_object_mut(), patch.as_object()) { for (k, v) in p { t.insert(k.clone(), v.clone()); } }
}
fn sv(d: &Value, k: &str) -> String { d.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string() }

fn export_report() -> Result<Value, String> {
    let (summary, status) = { let c = core(); (c.engine.summary(), c.engine.status.clone()) };
    let lock = HID.get_or_init(|| Mutex::new(None));
    let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() { *g = hidapi::HidApi::new().ok(); } else if let Some(h) = g.as_mut() { let _ = h.refresh_devices(); }
    let hid = g.as_ref().ok_or("USB HID could not be opened")?;
    Ok(hardware::export(hid, &summary, &status))
}

/// Every action the window can ask for, by channel name (called in-process by the native window).
pub fn ipc(channel: &str, data: Value) -> Result<Value, String> {
    let ok = Ok(json!(true));
    match channel {
        "state:get" => Ok(full_state(&core())),
        "effects:list" => Ok(effects::list_json()),
        "profile:setGlobal" => {
            let mut c = core();
            let saved = data.get("saved").cloned().or_else(|| c.store.profile()["global"].get("saved").cloned()).unwrap_or(json!({}));
            c.store.profile_mut()["global"] = json!({ "effect": data["effect"], "params": data["params"], "saved": saved });
            c.store.save(); c.engine.invalidate(); ok
        }
        "profile:set" => {
            { let mut c = core(); for k in ["brightness", "span"] { if let Some(v) = data.get(k) { c.store.profile_mut()[k] = v.clone(); } } c.store.save(); c.engine.invalidate(); }
            push_state(); ok
        }
        "device:set" => {
            { let mut c = core(); let key = sv(&data, "key"); let p = c.store.profile_mut(); merge(&mut p["devices"][&key], &data["patch"]); c.store.save();
              let Core { store, engine, .. } = &mut *c; engine.apply_modes(store, false); engine.invalidate(); }
            push_state(); ok
        }
        "zone:set" => {
            { let mut c = core(); let key = sv(&data, "key"); let p = c.store.profile_mut(); merge(&mut p["zones"][&key], &data["patch"]); c.store.save(); c.engine.invalidate(); }
            push_state(); ok
        }
        "zone:resize" => {
            {
                let mut c = core();
                let zk = format!("{}::{}", sv(&data, "deviceKey"), sv(&data, "zone"));
                let count = &data["count"];
                let sizes = c.store.settings_mut().entry("zoneSizes").or_insert(json!({}));
                if !sizes.is_object() { *sizes = json!({}); }
                let m = sizes.as_object_mut().unwrap();
                let n = count.as_f64().or_else(|| count.as_str().and_then(|s| s.parse().ok()));
                match n { Some(n) => { m.insert(zk, json!(n)); } None => { m.shift_remove(&zk); } }
                c.store.save();
                let Core { store, engine, .. } = &mut *c; engine.refresh(store);
            }
            push_state(); ok
        }
        "device:identify" => { core().engine.identify(data.as_str().unwrap_or("")); ok }
        "profiles:activate" => { activate_profile(data.as_str().unwrap_or("")); ok }
        "profiles:create" => {
            let n = { let mut c = core(); let from = data["copyFrom"].as_str().map(String::from); c.store.create_profile(&sv(&data, "name"), from.as_deref()) };
            activate_profile(&n); Ok(json!(n))
        }
        "profiles:rename" => { let r = core().store.rename_profile(&sv(&data, "from"), &sv(&data, "to")); push_state(); register_hotkeys(); Ok(json!(r)) }
        "profiles:delete" => {
            let r = { let mut c = core(); let r = c.store.delete_profile(data.as_str().unwrap_or("")); let Core { store, engine, .. } = &mut *c; engine.apply_modes(store, true); r };
            push_state(); Ok(json!(r))
        }
        "profiles:move" => { let r = core().store.move_profile(&sv(&data, "name"), data["dir"].as_i64().unwrap_or(0)); push_state(); Ok(json!(r)) }
        "profiles:export" => {
            let n = data.as_str().unwrap_or("").to_string();
            let dlg = rfd::FileDialog::new().set_title("Export profile").set_file_name(format!("{n}.sirgb.json")).add_filter("SiR RGB profile", &["json"]);
            let Some(path) = dlg.save_file() else { return Ok(json!(false)) };
            let prof = core().store.profiles().get(&n).cloned().unwrap_or(Value::Null);
            std::fs::write(path, serde_json::to_string_pretty(&json!({ "app": "SiR RGB Commander", "name": n, "profile": prof })).unwrap()).map_err(|e| e.to_string())?;
            ok
        }
        "profiles:import" => {
            let dlg = rfd::FileDialog::new().set_title("Import profile").add_filter("SiR RGB profile", &["json"]);
            let Some(path) = dlg.pick_file() else { return Ok(Value::Null) };
            let d: Value = serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let stem = path.file_name().map(|s| s.to_string_lossy().split('.').next().unwrap_or("").to_string()).unwrap_or_default();
            let name = d.get("name").and_then(|v| v.as_str()).map(String::from).unwrap_or(stem);
            let prof = d.get("profile").cloned().unwrap_or(d.clone());
            let n = core().store.import_profile(&name, &prof)?;
            push_state(); Ok(json!(n))
        }
        "power:set" => { set_power(data.as_bool().unwrap_or(true)); ok }
        "settings:set" => {
            let has = |k: &str| data.get(k).is_some();
            {
                let mut c = core();
                c.store.set_settings(&data);
                if has("colorOrder") { c.engine.reset_sent(); }
            }
            if has("hotkeys") || has("keybinds") { register_hotkeys(); }
            if has("audioDevice") && core().engine.needs.audio { set_needs(core().engine.needs); }
            if has("audioGain") { if let Some(a) = AUDIO.get() { a.send(audio::Cmd::Gain(data["audioGain"].as_f64().unwrap_or(100.0) as f32 / 100.0)); } }
            if has("launchAtLogin") || has("startMinimized") { apply_login_item(); }
            if has("offWhenAway") { update_blank(); }
            if has("networkLights") || has("networkHosts") { connect(); }
            push_state(); ok
        }
        "network:pair" => {
            let (hosts, known) = { let c = core(); let s = c.store.settings(); (net_hosts(s), net_paired(s)) };
            let (new, msgs) = drivers::network::pair(&hosts, &known);
            if !new.is_empty() {
                let mut all: Vec<Value> = known.iter().chain(new.iter()).map(|p| json!({ "ip": p.ip, "kind": p.kind, "token": p.token })).collect();
                all.dedup_by(|a, b| a["ip"] == b["ip"]);
                core().store.set_settings(&json!({ "networkPaired": all, "networkLights": true }));
                connect();
            }
            push_state();
            toast(&msgs.join(". "), None);
            Ok(json!({ "message": msgs.join(". ") }))
        }
        "network:forget" => { core().store.set_settings(&json!({ "networkPaired": [] })); connect(); push_state(); ok }
        "devices:report" => { shell_open(&format!("https://github.com/{}/issues/new?template=device-support.yml", updater::REPOSITORY)); ok }
        "apps:windows" => Ok(json!(apps::windows())),
        "apps:icon" => Ok(apps::icon(&sv(&data, "path"))),
        "apps:browse" => {
            let dlg = rfd::FileDialog::new().set_title("Choose a game or app").add_filter("Programs", &["exe"]);
            let Some(p) = dlg.pick_file() else { return Ok(Value::Null) };
            let path = p.display().to_string();
            Ok(json!({ "exe": automation::exe_key(&path), "path": path, "name": apps::friendly_name(&path) }))
        }
        "auto:status" => Ok(AUTO_STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or(json!({}))),
        "apps:running" => { let mut v: Vec<String> = automation::running_exes().into_iter().collect(); v.sort(); Ok(json!(v)) }
        "hotkeys:suspend" => { HOTKEYS_SUSPENDED.store(data.as_bool().unwrap_or(false), Ordering::SeqCst); register_hotkeys(); ok }
        "devices:rescan" => { connect(); ok }
        "hardware:scan" => { let s = core().engine.summary(); Ok(hardware::scan(&s)) }
        "conflicts" => Ok(json!(hardware::conflicts())),
        "shell:open" => { if let Some(u) = data.as_str().filter(|u| u.starts_with("https://")) { shell_open(u); } ok }
        "config:folder" => { let d = core().store.dir.clone(); let _ = std::fs::create_dir_all(&d); shell_open(&d.display().to_string()); ok }
        "audio:devices" => Ok(audio::list_devices()),
        "devices:export" => {
            let report = export_report()?;
            let dlg = rfd::FileDialog::new().set_title("Export device list").set_file_name(format!("SiR-RGB-devices-{}.json", &hardware::chrono_now()[..10])).add_filter("JSON", &["json"]);
            let Some(path) = dlg.save_file() else { return Ok(json!(false)) };
            std::fs::write(&path, serde_json::to_string_pretty(&report).unwrap()).map_err(|e| e.to_string())?;
            Ok(json!(path.display().to_string()))
        }
        "app:version" => Ok(json!(env!("CARGO_PKG_VERSION"))),
        "update:check" => {
            let r = updater::check();
            match r { Ok(v) => { core().update = Some(v.clone()); Ok(v) } Err(e) => Ok(json!({ "ok": false, "error": e, "currentVersion": env!("CARGO_PKG_VERSION") })) }
        }
        "update:install" => {
            let st = core().update.clone().ok_or("Check for updates first.")?;
            if st["updateAvailable"] != json!(true) { return Err("No update available.".into()); }
            let mut last = Instant::now();
            let path = updater::download(&st, |done, total| { if last.elapsed() > Duration::from_millis(100) { last = Instant::now(); emit("update:progress", json!({ "done": done, "total": total })); } })?;
            emit("update:progress", json!({ "done": st["size"], "total": st["size"], "installing": true }));
            updater::launch_installer(&path)?;
            std::thread::spawn(|| { std::thread::sleep(Duration::from_millis(800)); quit(); });
            ok
        }
        "update:open" => { let u = core().update.as_ref().and_then(|u| u["releaseUrl"].as_str().map(String::from)).unwrap_or(format!("https://github.com/{}/releases", updater::REPOSITORY)); shell_open(&u); ok }
        other => Err(format!("unknown channel {other}")),
    }
}

fn update_check_on_start() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(8));
        if !core().store.settings().get("checkUpdates").and_then(|v| v.as_bool()).unwrap_or(true) { return; }
        let r = updater::check();
        applog::log(&match &r { Ok(v) => format!("update check: latest {}, available {}", v["latestVersion"], v["updateAvailable"]), Err(e) => format!("update check failed: {e}") });
        if let Ok(v) = r {
            let avail = v["updateAvailable"] == json!(true);
            let ver = v["latestVersion"].as_str().unwrap_or("").to_string();
            core().update = Some(v);
            if avail { toast(&format!("SiR RGB Commander {ver} is available — Settings → Updates to install"), None); emit("update:available", json!(ver)); }
        }
    });
}

/// Background work that starts once the window exists.
/// Earlier versions drew the window with a browser engine (Electron, then WebView2), which kept its cache next to config.json.
/// The native window needs none of it, so those folders (and only those) are removed once.
fn remove_webview_cache() {
    let Some(dir) = std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("SiR RGB Commander")) else { return };
    const DIRS: [&str; 16] = ["Cache", "Code Cache", "DawnGraphiteCache", "DawnWebGPUCache", "GPUCache", "GPUPersistentCache", "GrShaderCache", "ShaderCache",
        "Local Storage", "Session Storage", "Network", "blob_storage", "Shared Dictionary", "Extension State", "EBWebView", "WebStorage"];
    const FILES: [&str; 6] = ["Local State", "Preferences", "DIPS", "DIPS-wal", "declarative_performance_observer.db", "declarative_performance_observer.db-journal"];
    if !dir.join("GPUCache").exists() && !dir.join("Local State").exists() { return; }
    let mut failed = vec![];
    for d in DIRS { let p = dir.join(d); if p.exists() { if let Err(e) = std::fs::remove_dir_all(&p) { failed.push(format!("{d}: {e}")); } } }
    for f in FILES { let p = dir.join(f); if p.exists() { if let Err(e) = std::fs::remove_file(&p) { failed.push(format!("{f}: {e}")); } } }
    applog::log(&if failed.is_empty() { "removed the old browser cache".to_string() } else { format!("removed the old browser cache, except {}", failed.join("; ")) });
}

pub fn start_backend() {
    if preview_only() { push_state(); engine_loop(); return; }
    push_state();
    register_hotkeys();
    events::start(on_event);
    automation_loop();
    applog::log(&format!("started {}", env!("CARGO_PKG_VERSION")));
    // Keep the sign-in entry pointing at this copy of the app (e.g. after moving from the 1.x build).
    if core().store.setting_bool("launchAtLogin") { std::thread::spawn(apply_login_item); }
    start_audio();
    engine_loop();
    connect();
    update_check_on_start();
}

/// Developer aid: SIRGB_PREVIEW=1 opens only the window (no devices, hotkeys, login item or update check),
/// next to a running copy, for checking the interface. Pair it with APPDATA pointing at a copy of the settings.
pub fn preview_only() -> bool { std::env::var_os("SIRGB_PREVIEW").is_some() }
/// In preview mode, SIRGB_PREVIEW_DEVICES=<file.json> shows a saved device list instead of an empty one.
/// Preview only: battery levels to show, from SIRGB_PREVIEW_BATTERY (JSON keyed by device key).
fn preview_battery() -> Option<Value> {
    if !preview_only() { return None; }
    serde_json::from_str(&std::env::var("SIRGB_PREVIEW_BATTERY").ok()?).ok()
}

fn preview_devices() -> Option<Value> {
    if !preview_only() { return None; }
    serde_json::from_str(&std::fs::read_to_string(std::env::var_os("SIRGB_PREVIEW_DEVICES")?).ok()?).ok()
}

fn main() {
    applog::install_panic_hook();
    let args: Vec<String> = std::env::args().collect();
    // The installer and uninstaller pass --quit to close a running copy.
    if args.iter().any(|a| a == "--quit") { platform::signal_existing_quit(); return; }
    let instance = if preview_only() { None } else {
        let Some(i) = platform::InstanceGuard::acquire() else { platform::signal_existing_show(); return; };
        Some(i)
    };
    if !preview_only() { remove_webview_cache(); }
    let store = Store::open();
    let start_hidden = args.iter().any(|a| a == "--hidden") || store.setting_bool("startMinimized");
    let _ = CORE.set(Arc::new(Mutex::new(Core { store, engine: Engine::new(), audio_state: json!({ "active": false }), hotkey_failures: vec![], update: None, tray_sig: String::new() })));
    VISIBLE.store(!start_hidden, Ordering::SeqCst);
    core().engine.preview = !start_hidden;
    // A second launch shows this window; the installer's --quit closes it.
    if let Some(instance) = instance { std::thread::spawn(move || loop {
        match instance.wait(1000) {
            Some(platform::Signal::Show) => show_window(),
            Some(platform::Signal::Quit) => { std::thread::spawn(quit); }
            None => {}
        }
    }); }
    if let Err(e) = ui::run(start_hidden) { applog::log(&format!("window failed: {e}")); }
    if !QUITTING.load(Ordering::SeqCst) { quit(); }
}

#[cfg(test)]
mod cache_tests {
    #[test]
    fn removes_only_the_old_browser_cache() {
        let root = std::env::var_os("SIRGB_CACHE_TEST").map(std::path::PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join(format!("sirgb-cache-test-{}", std::process::id())));
        let dir = root.join("SiR RGB Commander");
        std::fs::create_dir_all(dir.join("GPUCache").join("x")).unwrap();
        std::fs::write(dir.join("Local State"), "{}").unwrap();
        std::fs::write(dir.join("config.json"), "{}").unwrap();
        std::env::set_var("APPDATA", &root);
        super::remove_webview_cache();
        assert!(!dir.join("GPUCache").exists());
        assert!(!dir.join("Local State").exists());
        assert!(dir.join("config.json").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
