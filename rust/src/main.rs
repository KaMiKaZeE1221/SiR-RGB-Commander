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
mod store;
mod updater;

use device::{Detected, Host};
use engine::{close_hosts, Engine};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use store::Store;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub struct Core {
    pub store: Store,
    pub engine: Engine,
    audio_state: Value,
    hotkey_failures: Vec<String>,
    update: Option<Value>,
    tray_sig: String,
}

static CORE: OnceLock<Arc<Mutex<Core>>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();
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

fn core() -> MutexGuard<'static, Core> { CORE.get().unwrap().lock().unwrap_or_else(|e| e.into_inner()) }
fn app() -> &'static AppHandle { APP.get().unwrap() }
fn emit(ch: &str, v: Value) { if let Some(a) = APP.get() { let _ = a.emit(ch, v); } }
fn toast(text: &str, kind: Option<&str>) { emit("toast", json!({ "text": text, "kind": kind })); }
fn main_window() -> Option<WebviewWindow> { APP.get().and_then(|a| a.get_webview_window("main")) }

// ---------------------------------------------------------------- state
fn full_state(c: &Core) -> Value {
    let summaries: serde_json::Map<String, Value> = c.store.profiles().iter().map(|(n, p)| (n.clone(), json!({ "global": p["global"], "brightness": p["brightness"], "span": p["span"], "devices": p["devices"] }))).collect();
    json!({
        "settings": c.store.settings(), "activeProfile": c.store.active(), "profiles": c.store.profile_names(), "profile": c.store.profile(),
        "status": c.engine.status, "audio": c.audio_state, "keybinds": c.store.keybinds(), "defaultKeybinds": store::default_keybinds(),
        "hotkeyFailures": c.hotkey_failures, "devices": c.engine.summary(), "summaries": summaries, "version": env!("CARGO_PKG_VERSION"),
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
fn register_hotkeys() {
    let gs = app().global_shortcut();
    let _ = gs.unregister_all();
    let (on, k) = { let c = core(); (c.store.setting_bool("hotkeys"), c.store.keybinds()) };
    let mut failures = vec![];
    if on {
        let reg = |action: &str, acc: &str, f: Box<dyn Fn() + Send + Sync>, failures: &mut Vec<String>| {
            if acc.is_empty() { return; }
            let ok = gs.on_shortcut(acc, move |_a, _s, e| { if e.state() == ShortcutState::Pressed { let f = &f; f(); } }).is_ok();
            if !ok && !failures.iter().any(|x| x == action) { failures.push(action.to_string()); }
        };
        let s = |key: &str| k.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
        reg("power", &s("power"), Box::new(|| { let p = core().store.setting_bool("power"); set_power(!p); }), &mut failures);
        reg("brightUp", &s("brightUp"), Box::new(|| { let b = core().store.profile()["brightness"].as_i64().unwrap_or(100); set_brightness(b + 10); }), &mut failures);
        reg("brightDown", &s("brightDown"), Box::new(|| { let b = core().store.profile()["brightness"].as_i64().unwrap_or(100); set_brightness(b - 10); }), &mut failures);
        reg("nextProfile", &s("nextProfile"), Box::new(|| cycle_profile(1)), &mut failures);
        reg("prevProfile", &s("prevProfile"), Box::new(|| cycle_profile(-1)), &mut failures);
        let digits = s("profileDigits");
        if !digits.is_empty() {
            for i in 1..=9usize {
                reg("profileDigits", &format!("{digits}+{i}"), Box::new(move || { let n = core().store.profile_names().get(i - 1).cloned(); if let Some(n) = n { activate_profile(&n); } }), &mut failures);
            }
        }
    }
    core().hotkey_failures = failures;
}

// ---------------------------------------------------------------- tray
struct TrayWant { power: bool, active: String, names: Vec<String>, brightness: i64 }
fn tray_wanted(c: &mut Core) -> Option<TrayWant> {
    let w = TrayWant { power: c.store.setting_bool("power"), active: c.store.active(), names: c.store.profile_names(), brightness: c.store.profile()["brightness"].as_i64().unwrap_or(100) };
    let sig = format!("{}|{}|{:?}|{}", w.power, w.active, w.names, w.brightness);
    if sig == c.tray_sig { return None; }
    c.tray_sig = sig;
    Some(w)
}
fn build_tray_menu(w: TrayWant) {
    let a = app();
    let r = (|| -> tauri::Result<Menu<tauri::Wry>> {
        let title = MenuItem::with_id(a, "title", "SiR RGB Commander", false, None::<&str>)?;
        let power = MenuItem::with_id(a, "power", if w.power { "Turn lights off" } else { "Turn lights on" }, true, None::<&str>)?;
        let profs: Vec<CheckMenuItem<tauri::Wry>> = w.names.iter().map(|n| CheckMenuItem::with_id(a, format!("profile:{n}"), n, true, *n == w.active, None::<&str>)).collect::<Result<_, _>>()?;
        let pr: Vec<&dyn IsMenuItem<tauri::Wry>> = profs.iter().map(|x| x as &dyn IsMenuItem<tauri::Wry>).collect();
        let profile = Submenu::with_items(a, "Profile", true, &pr)?;
        let brs: Vec<CheckMenuItem<tauri::Wry>> = [100, 75, 50, 25, 10].iter().map(|b| CheckMenuItem::with_id(a, format!("bright:{b}"), format!("{b}%"), true, *b == w.brightness, None::<&str>)).collect::<Result<_, _>>()?;
        let br: Vec<&dyn IsMenuItem<tauri::Wry>> = brs.iter().map(|x| x as &dyn IsMenuItem<tauri::Wry>).collect();
        let bright = Submenu::with_items(a, "Brightness", true, &br)?;
        let open = MenuItem::with_id(a, "open", "Open", true, None::<&str>)?;
        let quit = MenuItem::with_id(a, "quit", "Quit", true, None::<&str>)?;
        Menu::with_items(a, &[&title, &PredefinedMenuItem::separator(a)?, &power, &profile, &bright, &PredefinedMenuItem::separator(a)?, &open, &quit])
    })();
    if let (Ok(menu), Some(t)) = (r, a.tray_by_id("main")) { let _ = t.set_menu(Some(menu)); }
}
fn on_menu(id: &str) {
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
fn update_visibility() {
    let Some(w) = main_window() else { return };
    let v = w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false);
    VISIBLE.store(v, Ordering::SeqCst);
    core().engine.preview = v;
    emit("win:visible", json!(v));
}
fn show_window() {
    if let Some(w) = main_window() { let _ = w.show(); let _ = w.unminimize(); let _ = w.set_focus(); }
    update_visibility();
}

fn quit() {
    if QUITTING.swap(true, Ordering::SeqCst) { return; }
    let _ = app().global_shortcut().unregister_all();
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
    app().exit(0);
}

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

#[tauri::command(async)]
fn ipc(channel: String, data: Value) -> Result<Value, String> {
    let ok = Ok(json!(true));
    match channel.as_str() {
        "state:get" => Ok(full_state(&core())),
        "effects:list" => Ok(effects::list_json()),
        "win:ctl" => {
            let w = main_window().ok_or("no window")?;
            match data.as_str() {
                Some("min") => { let _ = w.minimize(); }
                Some("max") => { if w.is_maximized().unwrap_or(false) { let _ = w.unmaximize(); } else { let _ = w.maximize(); } }
                Some("close") => { if core().store.setting_bool("closeToTray") { let _ = w.hide(); update_visibility(); } else { quit(); } }
                _ => {}
            }
            Ok(json!(w.is_maximized().unwrap_or(false)))
        }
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
            let mut dlg = rfd::FileDialog::new().set_title("Export profile").set_file_name(format!("{n}.sirgb.json")).add_filter("SiR RGB profile", &["json"]);
            if let Some(w) = main_window() { dlg = dlg.set_parent(&w); }
            let Some(path) = dlg.save_file() else { return Ok(json!(false)) };
            let prof = core().store.profiles().get(&n).cloned().unwrap_or(Value::Null);
            std::fs::write(path, serde_json::to_string_pretty(&json!({ "app": "SiR RGB Commander", "name": n, "profile": prof })).unwrap()).map_err(|e| e.to_string())?;
            ok
        }
        "profiles:import" => {
            let mut dlg = rfd::FileDialog::new().set_title("Import profile").add_filter("SiR RGB profile", &["json"]);
            if let Some(w) = main_window() { dlg = dlg.set_parent(&w); }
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
            let mut dlg = rfd::FileDialog::new().set_title("Choose a game or app").add_filter("Programs", &["exe"]);
            if let Some(w) = main_window() { dlg = dlg.set_parent(&w); }
            let Some(p) = dlg.pick_file() else { return Ok(Value::Null) };
            let path = p.display().to_string();
            Ok(json!({ "exe": automation::exe_key(&path), "path": path, "name": apps::friendly_name(&path) }))
        }
        "auto:status" => Ok(AUTO_STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or(json!({}))),
        "apps:running" => { let mut v: Vec<String> = automation::running_exes().into_iter().collect(); v.sort(); Ok(json!(v)) }
        "hotkeys:suspend" => { if data.as_bool().unwrap_or(false) { let _ = app().global_shortcut().unregister_all(); } else { register_hotkeys(); } push_state(); ok }
        "devices:rescan" => { connect(); ok }
        "hardware:scan" => { let s = core().engine.summary(); Ok(hardware::scan(&s)) }
        "conflicts" => Ok(json!(hardware::conflicts())),
        "shell:open" => { if let Some(u) = data.as_str().filter(|u| u.starts_with("https://")) { shell_open(u); } ok }
        "config:folder" => { let d = core().store.dir.clone(); let _ = std::fs::create_dir_all(&d); shell_open(&d.display().to_string()); ok }
        "audio:devices" => Ok(audio::list_devices()),
        "devices:export" => {
            let report = export_report()?;
            let mut dlg = rfd::FileDialog::new().set_title("Export device list").set_file_name(format!("SiR-RGB-devices-{}.json", &hardware::chrono_now()[..10])).add_filter("JSON", &["json"]);
            if let Some(w) = main_window() { dlg = dlg.set_parent(&w); }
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

fn main() {
    applog::install_panic_hook();
    let hidden = std::env::args().any(|a| a == "--hidden");
    let quit_arg = std::env::args().any(|a| a == "--quit"); // installer: ask a running copy to quit
    let store = Store::open();
    let start_hidden = hidden || store.setting_bool("startMinimized");
    let _ = CORE.set(Arc::new(Mutex::new(Core { store, engine: Engine::new(), audio_state: json!({ "active": false }), hotkey_failures: vec![], update: None, tray_sig: String::new() })));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_app, args, _cwd| { if args.iter().any(|a| a == "--quit") { std::thread::spawn(quit); } else { show_window(); } }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![ipc])
        .setup(move |a| {
            if quit_arg { std::process::exit(0); } // no copy was running
            let _ = APP.set(a.handle().clone());
            let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))?;
            TrayIconBuilder::with_id("main").icon(icon).tooltip("SiR RGB Commander").show_menu_on_left_click(false)
                .on_menu_event(|_a, e| { let id = e.id().as_ref().to_string(); std::thread::spawn(move || on_menu(&id)); })
                .on_tray_icon_event(|_t, e| { if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { show_window(); } })
                .build(a)?;
            if let Some(w) = a.get_webview_window("main") {
                let _ = w.set_shadow(true);
                w.on_window_event(|e| match e {
                    WindowEvent::CloseRequested { api, .. } => {
                        if !QUITTING.load(Ordering::SeqCst) {
                            api.prevent_close();
                            if core().store.setting_bool("closeToTray") { if let Some(w) = main_window() { let _ = w.hide(); } update_visibility(); } else { std::thread::spawn(quit); }
                        }
                    }
                    WindowEvent::Resized(_) => {
                        if let Some(w) = main_window() {
                            if w.is_minimized().unwrap_or(false) && core().store.setting_bool("minimizeToTray") { let _ = w.hide(); }
                            emit("win:state", json!({ "maximized": w.is_maximized().unwrap_or(false) }));
                        }
                        update_visibility();
                    }
                    WindowEvent::Focused(_) => update_visibility(),
                    _ => {}
                });
                if !start_hidden { let _ = w.show(); }
            }
            VISIBLE.store(!start_hidden, Ordering::SeqCst);
            core().engine.preview = !start_hidden;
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
            // Developer aid: SIRGB_SNAPSHOT=<dir> saves a screenshot of each view (README), then quits.
            if let Ok(dir) = std::env::var("SIRGB_SNAPSHOT") {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(6));
                    if let Ok(r) = export_report() { let _ = std::fs::write(std::path::Path::new(&dir).join("export.json"), serde_json::to_string_pretty(&r).unwrap()); }
                    let views = std::env::var("SIRGB_VIEWS").unwrap_or("lighting,devices,profiles,hardware,settings".into());
                    for v in views.split(',') {
                        let (v, scroll) = v.split_once('@').unwrap_or((v, "0"));
                        if let Some(w) = main_window() {
                            let _ = w.eval(&format!("(document.querySelector(/^[#.]/.test('{v}') ? '{v}' : '.nav[data-view=\"{v}\"]')).click(); setTimeout(() => [...document.querySelectorAll('*')].filter(e => e.scrollHeight > e.clientHeight + 40 && /auto|scroll/.test(getComputedStyle(e).overflowY)).forEach(e => e.scrollTop = {scroll}), 300)"));
                            std::thread::sleep(Duration::from_secs(if v == "hardware" { 12 } else { 3 }));
                            if let Ok(h) = w.hwnd() { screen::capture_window(h.0 as isize, &std::path::Path::new(&dir).join(format!("view-{}{}.bmp", v.trim_start_matches('#'), if scroll == "0" { String::new() } else { format!("-{scroll}") }))); }
                        }
                    }
                    quit();
                });
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building SiR RGB Commander")
        .run(|_a, e| { if let tauri::RunEvent::ExitRequested { api, code, .. } = e { if code.is_none() && !QUITTING.load(Ordering::SeqCst) { api.prevent_exit(); } } });
}
