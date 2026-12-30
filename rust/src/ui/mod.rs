//! The native window (egui 0.38.1 through eframe). It replaces the WebView2 page of earlier builds: the same
//! pages, the same look, and the same backend channels, called in-process instead of over IPC.

pub mod theme;
mod devices;
mod games;
mod hardware;
mod lighting;
mod profiles;
mod schedule;
mod settings;

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, Id, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, ViewportCommand};
use serde_json::{json, Value};

use crate::effects;
use theme::*;

// ------------------------------------------------------------------ start
fn renderer_choice() -> eframe::Renderer {
    match std::env::var("SIRGB_RENDERER").map(|v| v.to_ascii_lowercase()).as_deref() {
        Ok("opengl" | "gl" | "glow") => eframe::Renderer::Glow,
        _ => eframe::Renderer::D3d11,
    }
}

fn window_icon() -> Option<egui::IconData> {
    let exe = std::env::current_exe().ok()?;
    let (w, h, rgba) = crate::apps::extract(&exe.display().to_string(), 64)?;
    Some(egui::IconData { rgba, width: w as u32, height: h as u32 })
}

/// Opens the window and runs until it closes. Direct3D 11 needs far less video memory than OpenGL (about 85 MB
/// less per window on AMD cards); if it cannot start, the window falls back to OpenGL. `SIRGB_RENDERER=opengl`
/// forces OpenGL.
pub fn run(start_hidden: bool) -> Result<(), String> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("SiR RGB Commander")
        .with_app_id("com.sir.rgbcommander")
        .with_inner_size(std::env::var("SIRGB_PREVIEW_SIZE").ok().filter(|_| crate::preview_only()).and_then(|s| { let (w, h) = s.split_once('x')?; Some([w.parse().ok()?, h.parse().ok()?]) }).unwrap_or([1440.0f32, 900.0]))
        .with_min_inner_size([1120.0, 720.0])
        .with_decorations(false)
        .with_visible(!start_hidden);
    if let Some(icon) = window_icon() { viewport = viewport.with_icon(icon); }
    // The preview copy keeps its window state in a folder of its own, so it never changes the real one.
    let ppath = if crate::preview_only() { Some(std::env::temp_dir().join("sirgb-preview")) } else { None };
    let options = |renderer| eframe::NativeOptions { viewport: viewport.clone(), renderer, persist_window: !crate::preview_only(), persistence_path: ppath.clone(), ..Default::default() };
    let made = std::rc::Rc::new(std::cell::Cell::new(false));
    let creator = |made: std::rc::Rc<std::cell::Cell<bool>>| -> eframe::AppCreator<'static> {
        Box::new(move |cc| {
            made.set(true);
            Ok(Box::new(App::new(cc, start_hidden)))
        })
    };
    let mut r = renderer_choice();
    // SIRGB_PREVIEW_TRAY=1 gives the preview copy a tray icon too, for checking the tray round trip.
    let test_tray = crate::preview_only() && std::env::var_os("SIRGB_PREVIEW_TRAY").is_some();
    if !crate::preview_only() || test_tray { std::thread::Builder::new().name("tray".into()).spawn(desktop).ok(); }
    crate::start_backend();
    // Starting hidden opens no window at all, once the tray icon is there to open it from.
    if start_hidden && tray_ready() { AWAY.store(true, Ordering::SeqCst); }
    loop {
        if AWAY.load(Ordering::SeqCst) {
            if !wait_in_tray() { return Ok(()); }
        }
        made.set(false);
        let mut res = eframe::run_native("SiR RGB Commander", options(r), creator(made.clone()));
        if res.is_err() && r != eframe::Renderer::Glow && !made.get() {
            crate::applog::log(&format!("Direct3D 11 did not start ({:?}); using OpenGL", res.as_ref().err()));
            r = eframe::Renderer::Glow;
            res = eframe::run_native("SiR RGB Commander", options(r), creator(made.clone()));
        }
        *crate::UI_CTX.lock().unwrap_or_else(|e| e.into_inner()) = None;
        crate::set_visible(false);
        if res.is_err() || !AWAY.load(Ordering::SeqCst) || crate::quitting() { return res.map_err(|e| e.to_string()); }
    }
}

// ------------------------------------------------------------------ tray
// Closing or minimizing to the tray closes the window for real, as SiR Audio does: with no window there is
// nothing to draw, and all of its video memory goes back to games. The tray icon and hotkeys live on a thread
// of their own, so they keep working, and opening the window from the tray makes a new one.

/// The window was closed to the tray.
static AWAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Asks for the window to be opened again.
static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Minimized to the taskbar: the window is closed too, and a stand-in with no graphics keeps the taskbar button.
static PARKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TRAY_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TRAY_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The page to show when the window opens again.
static LAST_PAGE: std::sync::Mutex<Option<Page>> = std::sync::Mutex::new(None);

/// True when the window is in the tray and has been asked to open; false when there is a window to show.
pub fn open_window() -> bool {
    if !AWAY.load(Ordering::SeqCst) { return false; }
    OPEN.store(true, Ordering::SeqCst);
    true
}

/// Wakes the tray thread so it picks up a new menu or hotkeys at once.
pub fn wake_desktop() {
    let t = TRAY_THREAD.load(Ordering::SeqCst);
    if t != 0 { unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(t, windows_sys::Win32::UI::WindowsAndMessaging::WM_NULL, 0, 0); } }
}

fn tray_ready() -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while !TRAY_UP.load(Ordering::SeqCst) { if Instant::now() > end { return false; } std::thread::sleep(Duration::from_millis(10)); }
    true
}

/// Answers Windows' messages for this thread (other programs wait for that) until the window is wanted again.
/// False when the app is quitting instead.
fn wait_in_tray() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, QS_ALLINPUT};
    crate::set_visible(false);
    let parked = PARKED.load(Ordering::SeqCst);
    crate::applog::log(if parked { "window minimized (closed until it is opened again)" } else { "window closed to the tray" });
    let mut stand_in = if parked { stand_in() } else { std::ptr::null_mut() };
    // Preview only: SIRGB_PREVIEW_REOPEN=<seconds> opens the window again by itself.
    let reopen = std::env::var("SIRGB_PREVIEW_REOPEN").ok().filter(|_| crate::preview_only()).and_then(|v| v.parse::<u64>().ok()).map(|n| Instant::now() + Duration::from_secs(n));
    while !OPEN.swap(false, Ordering::SeqCst) {
        if crate::quitting() { return false; }
        if reopen.is_some_and(|t| Instant::now() >= t) { break; }
        // Its taskbar button was closed with "Close to tray" on: carry on in the tray.
        if !stand_in.is_null() && !PARKED.load(Ordering::SeqCst) { unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(stand_in); } stand_in = std::ptr::null_mut(); }
        unsafe {
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 200, QS_ALLINPUT);
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
        }
    }
    AWAY.store(false, Ordering::SeqCst);
    if !stand_in.is_null() { STAND_IN.store(stand_in as isize, Ordering::SeqCst); }
    PARKED.store(false, Ordering::SeqCst);
    true
}

/// The stand-in, closed once the new window is up (so the taskbar button never goes away in between).
static STAND_IN: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
fn drop_stand_in() {
    let h = STAND_IN.swap(0, Ordering::SeqCst);
    if h != 0 { unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(h as _); } }
}

/// A plain, minimized window with the app's name and icon. It draws nothing (so it needs no video memory);
/// clicking its taskbar button opens the real window again.
fn stand_in() -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn proc(h: windows_sys::Win32::Foundation::HWND, msg: u32, w: usize, l: isize) -> isize {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        match msg {
            WM_SYSCOMMAND if matches!(w & 0xFFF0, x if x == SC_RESTORE as usize || x == SC_MAXIMIZE as usize) => { OPEN.store(true, Ordering::SeqCst); 0 }
            // Clicking a minimized window's button can also just activate it.
            WM_ACTIVATE if (w & 0xFFFF) != 0 => { OPEN.store(true, Ordering::SeqCst); 0 }
            WM_CLOSE => {
                let to_tray = crate::core().store.setting_bool("closeToTray") && TRAY_UP.load(Ordering::SeqCst);
                if to_tray { PARKED.store(false, Ordering::SeqCst); } else { std::thread::spawn(crate::quit); }
                0
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class: Vec<u16> = "SiRRGBCommanderStandIn".encode_utf16().chain(Some(0)).collect();
        let title: Vec<u16> = "SiR RGB Commander".encode_utf16().chain(Some(0)).collect();
        let icon = LoadIconW(inst, 1 as _);
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class.as_ptr(), hIcon: icon, ..std::mem::zeroed() };
        RegisterClassW(&wc);
        let h = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 400, 300, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        if !h.is_null() { ShowWindow(h, SW_SHOWMINNOACTIVE); }
        h
    }
}

/// Tray icon, its menu and the global hotkeys, with a message loop of their own.
fn desktop() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, QS_ALLINPUT};
    TRAY_THREAD.store(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }, Ordering::SeqCst);
    let mut d = Desk { tray: None, hotkeys: global_hotkey::GlobalHotKeyManager::new().ok(), registered: vec![] };
    d.create_tray();
    global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(|e: global_hotkey::GlobalHotKeyEvent| {
        if e.state != global_hotkey::HotKeyState::Pressed { return; }
        let hit = HOTKEY_MAP.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(id, ..)| *id == e.id).map(|(_, a, d)| (a.clone(), *d));
        if let Some((a, d)) = hit { if crate::preview_only() { crate::applog::log(&format!("hotkey: {a}")); } std::thread::spawn(move || crate::hotkey_action(&a, d)); }
    }));
    TRAY_UP.store(d.tray.is_some(), Ordering::SeqCst);
    loop {
        if let Some(w) = crate::TRAY_WANT.lock().unwrap_or_else(|e| e.into_inner()).take() { d.rebuild_tray_menu(w); }
        if crate::HOTKEYS_DIRTY.swap(false, Ordering::SeqCst) { d.register_hotkeys(); }
        unsafe {
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 1000, QS_ALLINPUT);
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
        }
    }
}

struct Desk { tray: Option<tray_icon::TrayIcon>, hotkeys: Option<global_hotkey::GlobalHotKeyManager>, registered: Vec<global_hotkey::hotkey::HotKey> }

// ------------------------------------------------------------------ app state
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page { Lighting, Devices, Profiles, Games, Schedule, Hardware, Settings }
const PAGES: [(Page, &str, &str); 7] = [
    (Page::Lighting, "Lighting", icon::LIGHTBULB), (Page::Devices, "Devices", icon::CPU), (Page::Profiles, "Profiles", icon::COLLECTION),
    (Page::Games, "Games", icon::CONTROLLER), (Page::Schedule, "Schedule", icon::CLOCK), (Page::Hardware, "Hardware", icon::MOTHERBOARD), (Page::Settings, "Settings", icon::GEAR),
];

/// Results of backend calls that run off the UI thread.
pub enum Tag { HwScan, Pair, UpdCheck, UpdInstall, Export { report: bool }, Imported, Exported, Browse, Windows, AutoStatus, AudioDevices, Conflicts, Renamed, Toast(String) }

pub struct Toast { text: String, error: bool, at: Instant }

pub enum Modal {
    Prompt { title: String, value: String, ok: String, act: PromptAct, focus: bool },
    Confirm { title: String, text: String, ok: String, act: ConfirmAct },
    PickGame { list: Vec<Value>, search: String, sel: Option<usize>, loading: bool },
}
pub enum PromptAct { Rename(String), Duplicate(String), New }
pub enum ConfirmAct { DeleteProfile(String), RemoveGame(usize) }

/// An animated effect preview (gallery tile, profile card, game banner).
pub struct Preview { inst: effects::Instance, p: effects::P, sig: String, pub cols: Vec<[f32; 3]>, frame: u64 }

pub struct App {
    pub st: Value,
    pub page: Page,
    pub defs: Vec<effects::Def>,
    pub target: String,
    pub cat: String,
    pub frame: Value,
    pub audio_level: f32,
    pub previews: HashMap<String, Preview>,
    pub toasts: Vec<Toast>,
    pub modal: Option<Modal>,
    pub hw: Option<Value>,
    pub hw_busy: bool,
    pub auto: Value,
    auto_at: Option<Instant>,
    pub audio_devices: Option<Value>,
    audio_at: Option<Instant>,
    pub update: Option<Value>,
    pub update_progress: Option<(f64, f64)>,
    pub pair_msg: String,
    pub exporting: bool,
    pub icons: HashMap<String, Option<egui::TextureHandle>>,
    icon_tx: Sender<(String, Option<(i32, i32, Vec<u8>)>)>,
    icon_rx: Receiver<(String, Option<(i32, i32, Vec<u8>)>)>,
    /// Text being typed into a field, keyed by field, until it is committed.
    pub edits: HashMap<String, String>,
    /// Selected colour index of each multi-colour parameter.
    pub sel_color: HashMap<String, usize>,
    pub capture: Option<(String, Option<String>)>,
    jobs: Sender<(String, Value)>,
    res_tx: Sender<(Tag, Result<Value, String>)>,
    res_rx: Receiver<(Tag, Result<Value, String>)>,
    hidden: bool,
    minimized: bool,
    maximized: bool,

    t0: Instant,
    last_t: f32,
    accent_sig: String,
    snap: Option<Snap>,
    snap_scroll: Option<f32>,
}

/// Developer aid (README screenshots): SIRGB_SNAPSHOT=<dir> saves each page as a BMP, then quits.
/// SIRGB_VIEWS picks the pages (default: all), e.g. "lighting,devices@600" (with a scroll offset).
struct Snap { dir: std::path::PathBuf, views: Vec<(Page, f32, String)>, idx: usize, at: Instant, shot: bool }

/// Hotkey id -> (action, digit), read by the hotkey event handler.
static HOTKEY_MAP: std::sync::Mutex<Vec<(u32, String, usize)>> = std::sync::Mutex::new(Vec::new());

impl App {
    fn new(cc: &eframe::CreationContext<'_>, start_hidden: bool) -> Self {
        let ctx = cc.egui_ctx.clone();
        install_fonts(&ctx);
        apply_style(&ctx);
        // Ordered calls: settings and colour changes must reach the backend in the order they were made.
        let (jobs, jobs_rx) = channel::<(String, Value)>();
        std::thread::Builder::new().name("ui-calls".into()).spawn(move || {
            for (ch, data) in jobs_rx { if let Err(e) = crate::ipc(&ch, data) { crate::toast(&e, Some("error")); } }
        }).ok();
        let (res_tx, res_rx) = channel();
        let (icon_tx, icon_rx) = channel();
        let st = crate::full_state(&crate::core());
        let app = App {
            st, page: LAST_PAGE.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(Page::Lighting), defs: effects::effects(), target: "global".into(), cat: "All".into(), frame: Value::Null, audio_level: 0.0,
            previews: HashMap::new(), toasts: vec![], modal: None, hw: None, hw_busy: false, auto: json!({}), auto_at: None,
            audio_devices: None, audio_at: None, update: None, update_progress: None, pair_msg: String::new(), exporting: false,
            icons: HashMap::new(), icon_tx, icon_rx, edits: HashMap::new(), sel_color: HashMap::new(), capture: None,
            jobs, res_tx, res_rx,
            hidden: false, minimized: false, maximized: false, t0: Instant::now(), last_t: 0.0, accent_sig: String::new(),
            snap_scroll: None,
            snap: std::env::var("SIRGB_SNAPSHOT").ok().map(|d| {
                let names = std::env::var("SIRGB_VIEWS").unwrap_or("lighting,devices,profiles,games,schedule,hardware,settings".into());
                let views = names.split(',').filter_map(|v| {
                    let (v, scroll) = v.split_once('@').unwrap_or((v, "0"));
                    let page = PAGES.iter().find(|(_, l, _)| l.eq_ignore_ascii_case(v.trim()))?.0;
                    Some((page, scroll.parse().unwrap_or(0.0), format!("view-{}{}", v.trim(), if scroll == "0" { String::new() } else { format!("-{scroll}") })))
                }).collect();
                Snap { dir: d.into(), views, idx: 0, at: Instant::now() + Duration::from_secs(4), shot: false }
            }),
        };
        let _ = start_hidden;
        // What happened while there was no window is already in the fresh state above.
        crate::EVENTS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(c, _)| c == "toast" || c.starts_with("update:"));
        *crate::UI_CTX.lock().unwrap_or_else(|e| e.into_inner()) = Some(ctx.clone());
        crate::set_visible(true);
        drop_stand_in();
        app.spawn("conflicts", Value::Null, Tag::Conflicts);
        app
    }

    // -------------------------------------------------------------- backend calls
    /// Fire-and-forget call, run in order on the calls thread.
    pub fn call(&self, ch: &str, data: Value) { let _ = self.jobs.send((ch.to_string(), data)); }
    /// A call whose result the UI needs (or that can take a while: dialogs, scans, downloads).
    pub fn spawn(&self, ch: &str, data: Value, tag: Tag) {
        let (tx, ch) = (self.res_tx.clone(), ch.to_string());
        std::thread::spawn(move || {
            let r = crate::ipc(&ch, data);
            let _ = tx.send((tag, r));
            if let Some(c) = crate::ui_ctx() { c.request_repaint(); }
        });
    }
    pub fn settings(&self) -> &Value { &self.st["settings"] }
    pub fn sbool(&self, k: &str) -> bool { self.st["settings"][k].as_bool().unwrap_or(false) }
    pub fn prof(&self) -> &Value { &self.st["profile"] }
    pub fn devices(&self) -> Vec<Value> { self.st["devices"].as_array().cloned().unwrap_or_default() }
    /// Sets one setting locally (so the control updates at once) and in the backend.
    pub fn set_setting(&mut self, key: &str, v: Value) {
        self.st["settings"][key] = v.clone();
        self.call("settings:set", json!({ key: v }));
    }
    pub fn toast(&mut self, text: impl Into<String>, error: bool) { self.toasts.push(Toast { text: text.into(), error, at: Instant::now() }); }
    pub fn def(&self, id: &str) -> Option<&effects::Def> { self.defs.iter().find(|d| d.id == id) }
    pub fn effect_name(&self, id: &str) -> String { self.def(id).map(|d| d.name.to_string()).unwrap_or_else(|| id.to_string()) }
    pub fn time(&self) -> f32 { self.t0.elapsed().as_secs_f32() }

    /// Exe icon as a texture; loaded once in the background.
    pub fn exe_icon(&mut self, path: &str) -> Option<egui::TextureHandle> {
        if path.is_empty() { return None; }
        let k = path.to_lowercase();
        if let Some(t) = self.icons.get(&k) { return t.clone(); }
        self.icons.insert(k.clone(), None);
        let (tx, p) = (self.icon_tx.clone(), path.to_string());
        std::thread::spawn(move || {
            let r = crate::apps::extract(&p, 64);
            let _ = tx.send((k, r));
            if let Some(c) = crate::ui_ctx() { c.request_repaint(); }
        });
        None
    }

    /// Renders (and caches) an animated preview of `effect` with `params`, `n` LEDs wide. `key` names the tile.
    pub fn preview(&mut self, key: &str, effect: &str, params: &Value, n: usize) -> Vec<[f32; 3]> {
        let sig = format!("{effect}|{n}|{params}");
        let t = self.time();
        let fid = (t * 30.0) as u64;
        let need_new = self.previews.get(key).map(|p| p.inst.id != effect || p.cols.len() != n && !p.cols.is_empty()).unwrap_or(true);
        if need_new {
            self.previews.insert(key.to_string(), Preview { inst: effects::Instance::new(effect, n), p: effects::resolve(effect, params), sig: sig.clone(), cols: vec![], frame: u64::MAX });
        }
        let pv = self.previews.get_mut(key).unwrap();
        if pv.sig != sig { pv.p = effects::resolve(effect, params); pv.sig = sig; }
        if pv.frame != fid {
            pv.frame = fid;
            let audio = fake_audio(t);
            let screen = fake_screen(t);
            let ctx = effects::Ctx { t, dt: 1.0 / 30.0, audio: &audio, cpu: 0.5 + 0.4 * (t * 0.7).sin(), screen: &screen };
            pv.cols = pv.inst.render(&ctx, &pv.p).to_vec();
        }
        pv.cols.clone()
    }

}

impl Desk {
    fn create_tray(&mut self) {
        if crate::preview_only() && std::env::var_os("SIRGB_PREVIEW_TRAY").is_none() { return; }
        use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
        let small = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON).max(16) as u32 };
        let mut b = TrayIconBuilder::new().with_tooltip("SiR RGB Commander").with_menu_on_left_click(false);
        if let Ok(icon) = Icon::from_resource(1, Some((small, small))) { b = b.with_icon(icon); }
        self.tray = b.build().ok();
        tray_icon::menu::MenuEvent::set_event_handler(Some(std::sync::Arc::new(|e: tray_icon::menu::MenuEvent| {
            let id = e.id.0.clone();
            std::thread::spawn(move || crate::on_menu(&id));
        })));
        TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| {
            match e {
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => crate::show_window(),
                _ => {}
            }
        }));
    }

    fn rebuild_tray_menu(&mut self, w: crate::TrayWant) {
        use tray_icon::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
        let Some(tray) = &self.tray else { return };
        let menu = Menu::new();
        let title = MenuItem::with_id("title", "SiR RGB Commander", false, None);
        let power = CheckMenuItem::with_id("power", "Lights on", true, w.power, None);
        let profs: Vec<CheckMenuItem> = w.names.iter().map(|n| CheckMenuItem::with_id(format!("profile:{n}"), n, true, *n == w.active, None)).collect();
        let pref: Vec<&dyn IsMenuItem> = profs.iter().map(|p| p as &dyn IsMenuItem).collect();
        let profile = Submenu::with_items("Profile", true, &pref);
        let brights: Vec<CheckMenuItem> = [100, 75, 50, 25, 10].iter().map(|b| CheckMenuItem::with_id(format!("bright:{b}"), format!("{b}%"), true, w.brightness == *b, None)).collect();
        let bref: Vec<&dyn IsMenuItem> = brights.iter().map(|p| p as &dyn IsMenuItem).collect();
        let bright = Submenu::with_items("Brightness", true, &bref);
        let open = MenuItem::with_id("open", "Open SiR RGB Commander", true, None);
        let quit = MenuItem::with_id("quit", "Quit", true, None);
        let ok = (|| -> Result<(), tray_icon::menu::Error> {
            menu.append(&title)?; menu.append(&PredefinedMenuItem::separator())?; menu.append(&power)?;
            if let Ok(p) = profile { menu.append(&p)?; }
            if let Ok(b) = bright { menu.append(&b)?; }
            menu.append(&PredefinedMenuItem::separator())?; menu.append(&open)?; menu.append(&quit)?;
            Ok(())
        })();
        if ok.is_ok() { tray.set_menu(Some(Box::new(menu))); }
        let _ = tray.set_tooltip(Some(format!("SiR RGB Commander · {}{}", w.active, if w.power { "" } else { " (lights off)" })));
    }

    fn register_hotkeys(&mut self) {
        let Some(m) = &self.hotkeys else { return };
        for h in self.registered.drain(..) { let _ = m.unregister(h); }
        let mut map = vec![];
        let mut failed: Vec<String> = vec![];
        for (action, acc, digit) in crate::hotkey_bindings() {
            match acc.parse::<global_hotkey::hotkey::HotKey>() {
                Ok(h) => {
                    if m.register(h).is_ok() { map.push((h.id(), action.clone(), digit)); self.registered.push(h); }
                    else if !failed.contains(&action) { failed.push(action); }
                }
                Err(_) => if !failed.contains(&action) { failed.push(action) },
            }
        }
        *HOTKEY_MAP.lock().unwrap_or_else(|e| e.into_inner()) = map;
        std::thread::spawn(move || crate::set_hotkey_failures(failed));
    }
}

impl App {

    // -------------------------------------------------------------- events
    fn pump(&mut self, ctx: &egui::Context) {
        let events: Vec<(String, Value)> = std::mem::take(&mut *crate::EVENTS.lock().unwrap_or_else(|e| e.into_inner()));
        for (ch, v) in events {
            match ch.as_str() {
                "state" => {
                    let prev = self.st["activeProfile"].clone();
                    self.st = v;
                    if prev != self.st["activeProfile"] { self.edits.clear(); }
                }
                "status" => { self.st["status"] = v; }
                "battery" => { self.st["battery"] = v; }
                "toast" => { let e = v["kind"].as_str() == Some("error"); self.toast(v["text"].as_str().unwrap_or(""), e); }
                "audioState" => { self.st["audio"] = v; self.audio_devices = None; }
                "update:progress" => {
                    self.update_progress = Some((v["done"].as_f64().unwrap_or(0.0), v["total"].as_f64().unwrap_or(0.0)));
                    if v["installing"] == json!(true) { if let Some(u) = self.update.as_mut().filter(|u| u.is_object()) { u["busy"] = json!("Starting the installer…"); } }
                }
                // The backend sends just the new version number here.
                "update:available" => {
                    let ver = v.as_str().map(String::from).unwrap_or_else(|| v["latestVersion"].as_str().unwrap_or("").to_string());
                    if !self.update.as_ref().map(|u| u["busy"].is_string()).unwrap_or(false) { self.update = Some(json!({ "ok": true, "updateAvailable": true, "latestVersion": ver })); }
                }
                "win:show" => self.show(ctx),
                _ => {}
            }
        }
        if let Some(f) = crate::FRAME.lock().unwrap_or_else(|e| e.into_inner()).take() { self.frame = f; }
        self.audio_level = *crate::AUDIO_LEVEL.lock().unwrap_or_else(|e| e.into_inner());
        while let Ok((k, img)) = self.icon_rx.try_recv() {
            let tex = img.map(|(w, h, px)| ctx.load_texture(format!("ico:{k}"), egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px), egui::TextureOptions::LINEAR));
            self.icons.insert(k, tex);
        }
        while let Ok((tag, r)) = self.res_rx.try_recv() { self.on_result(tag, r); }
        let accent = self.st["settings"]["accent"].as_str().unwrap_or("#7c5cff").to_string();
        if accent != self.accent_sig {
            set_accent(hex(&accent).unwrap_or(Color32::from_rgb(0x7c, 0x5c, 0xff)));
            apply_style(ctx);
            self.accent_sig = accent;
        }
        // Games and Schedule show what the automation sees, refreshed every 2 seconds.
        if matches!(self.page, Page::Games | Page::Schedule) && !self.hidden && self.auto_at.map(|t| t.elapsed() > Duration::from_secs(2)).unwrap_or(true) {
            self.auto_at = Some(Instant::now());
            self.spawn("auto:status", Value::Null, Tag::AutoStatus);
        }
    }

    pub fn want_audio_devices(&mut self) {
        if self.audio_at.map(|t| t.elapsed() < Duration::from_secs(15)).unwrap_or(false) && self.audio_devices.is_some() { return; }
        if self.audio_at.map(|t| t.elapsed() < Duration::from_secs(2)).unwrap_or(false) { return; }
        self.audio_at = Some(Instant::now());
        self.spawn("audio:devices", Value::Null, Tag::AudioDevices);
    }

    fn on_result(&mut self, tag: Tag, r: Result<Value, String>) {
        match tag {
            Tag::HwScan => { self.hw_busy = false; self.hw = Some(r.unwrap_or_else(|e| json!({ "error": e }))); }
            Tag::Pair => { self.pair_msg = r.map(|v| v["message"].as_str().unwrap_or("").to_string()).unwrap_or_else(|e| e); }
            Tag::UpdCheck => { self.update = Some(r.unwrap_or_else(|e| json!({ "ok": false, "error": e }))); }
            Tag::UpdInstall => {
                if let Err(e) = r { if let Some(u) = self.update.as_mut() { if !u.is_object() { *u = json!({}); } u["busy"] = Value::Null; u["ok"] = json!(false); u["error"] = json!(e); } self.update_progress = None; }
            }
            Tag::Export { report } => {
                self.exporting = false;
                match r {
                    Ok(Value::String(p)) => {
                        if report { self.call("devices:report", Value::Null); self.toast(format!("Attach {p} to the GitHub issue"), false); }
                        else { self.toast(format!("Device list saved to {p}"), false); }
                    }
                    Ok(_) => {}
                    Err(e) => self.toast(format!("Export failed: {e}"), true),
                }
            }
            Tag::Imported => match r { Ok(Value::String(n)) => self.toast(format!("Imported “{n}”"), false), Err(e) => self.toast(e, true), _ => {} },
            Tag::Exported => match r { Ok(Value::Bool(true)) => self.toast("Profile exported", false), Err(e) => self.toast(e, true), _ => {} },
            Tag::Browse => { if let Ok(a) = r { if a.is_object() { games::add_game(self, &a); } } }
            Tag::Windows => { if let Some(Modal::PickGame { list, loading, .. }) = self.modal.as_mut() { *list = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default(); *loading = false; } }
            Tag::AutoStatus => { if let Ok(v) = r { self.auto = v; } }
            Tag::AudioDevices => { if let Ok(v) = r { self.audio_devices = Some(v); } }
            Tag::Conflicts => {
                let c: Vec<String> = r.ok().and_then(|v| v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())).unwrap_or_default();
                if !c.is_empty() { self.toast(format!("Other RGB apps running: {}. They may override colors", c.join(", ")), true); }
            }
            Tag::Renamed => { if r.ok() == Some(json!(false)) { self.toast("That name is taken", true); } }
            Tag::Toast(t) => { if r.is_ok() && !t.is_empty() { self.toast(t, false); } }
        }
    }

    fn snapshot(&mut self, ctx: &egui::Context) {
        let Some(s) = self.snap.as_mut() else { return };
        ctx.request_repaint_after(Duration::from_millis(200));
        if Instant::now() < s.at { return; }
        let Some((page, scroll, name)) = s.views.get(s.idx).cloned() else { self.snap = None; std::thread::spawn(crate::quit); return };
        if !s.shot {
            s.shot = true;
            s.at = Instant::now() + Duration::from_secs(if page == Page::Hardware { 10 } else { 3 });
            self.page = page;
            if page == Page::Hardware && self.hw.is_none() { self.scan_hardware(); }
            if scroll > 0.0 { self.snap_scroll = Some(scroll); }
            return;
        }
        let path = s.dir.join(format!("{name}.bmp"));
        s.idx += 1;
        s.shot = false;
        s.at = Instant::now() + Duration::from_millis(300);
        std::thread::spawn(move || {
            let title: Vec<u16> = "SiR RGB Commander".encode_utf16().chain(Some(0)).collect();
            let h = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(std::ptr::null(), title.as_ptr()) };
            if !h.is_null() { crate::screen::capture_window(h as isize, &path); }
        });
    }

    // -------------------------------------------------------------- window
    fn show(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
    /// Closes the window to the tray (falls back to hiding it if there is no tray icon to bring it back).
    fn hide(&mut self, ctx: &egui::Context) {
        self.hidden = true;
        *LAST_PAGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.page);
        if TRAY_UP.load(Ordering::SeqCst) { AWAY.store(true, Ordering::SeqCst); ctx.send_viewport_cmd(ViewportCommand::Close); }
        else { ctx.send_viewport_cmd(ViewportCommand::Visible(false)); }
    }
    /// Minimizes to the taskbar by closing the window behind a stand-in that keeps its button.
    fn park(&mut self, ctx: &egui::Context) {
        self.hidden = true;
        *LAST_PAGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.page);
        PARKED.store(true, Ordering::SeqCst);
        AWAY.store(true, Ordering::SeqCst);
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    fn window_state(&mut self, ctx: &egui::Context) {
        let (close, minimized, maximized) = ctx.input(|i| { let v = i.viewport(); (v.close_requested(), v.minimized.unwrap_or(false), v.maximized.unwrap_or(false)) });
        self.maximized = maximized;
        if close && !crate::quitting() && !AWAY.load(Ordering::SeqCst) {
            if self.sbool("closeToTray") && TRAY_UP.load(Ordering::SeqCst) { self.hide(ctx); }
            else { ctx.send_viewport_cmd(ViewportCommand::CancelClose); if self.sbool("closeToTray") { self.hide(ctx); } else { std::thread::spawn(crate::quit); } }
        }
        if minimized && !self.minimized && !self.hidden {
            if self.sbool("minimizeToTray") { self.hide(ctx); ctx.send_viewport_cmd(ViewportCommand::Minimized(false)); }
            else if !crate::preview_only() || std::env::var_os("SIRGB_PREVIEW_TRAY").is_some() { self.park(ctx); }
        }
        self.minimized = minimized;
        crate::set_visible(!self.hidden && !self.minimized);
    }

    fn resize_edges(&self, ui: &Ui) {
        if self.maximized { return; }
        use egui::ResizeDirection as D;
        let ctx = ui.ctx();
        let screen = ctx.content_rect();
        let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
        let m = 5.0;
        let (l, r, t, b) = (p.x <= screen.left() + m, p.x >= screen.right() - m, p.y <= screen.top() + m, p.y >= screen.bottom() - m);
        let dir = match (l, r, t, b) {
            (true, _, true, _) => Some((D::NorthWest, CursorIcon::ResizeNorthWest)),
            (_, true, true, _) => Some((D::NorthEast, CursorIcon::ResizeNorthEast)),
            (true, _, _, true) => Some((D::SouthWest, CursorIcon::ResizeSouthWest)),
            (_, true, _, true) => Some((D::SouthEast, CursorIcon::ResizeSouthEast)),
            (true, ..) => Some((D::West, CursorIcon::ResizeWest)),
            (_, true, ..) => Some((D::East, CursorIcon::ResizeEast)),
            (_, _, true, _) => Some((D::North, CursorIcon::ResizeNorth)),
            (.., true) => Some((D::South, CursorIcon::ResizeSouth)),
            _ => None,
        };
        if let Some((d, c)) = dir {
            ctx.set_cursor_icon(c);
            if ctx.input(|i| i.pointer.primary_pressed()) { ctx.send_viewport_cmd(ViewportCommand::BeginResize(d)); }
        }
    }

    // -------------------------------------------------------------- chrome
    fn title_bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        gradient_v(&p, rect, Color32::from_rgb(0x0f, 0x11, 0x1a), Color32::from_rgb(0x0c, 0x0d, 0x14));
        let line = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 1.0), rect.max);
        p.rect_filled(line, 0, LINE);
        let mut cols: Vec<Color32> = RAINBOW.iter().map(|c| alpha(*c, 0.55)).collect();
        cols.truncate(7);
        stops_rect(&p, line, &cols);
        // Drag anywhere that is not a control; double-click maximizes.
        let bg = ui.interact(rect, Id::unique("titlebar-drag"), Sense::click_and_drag());
        if bg.drag_started() { ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag); }
        if bg.double_clicked() { ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!self.maximized)); }

        // Brand: spinning rainbow logo and the name.
        let t = self.time();
        let logo = Rect::from_center_size(pos2(rect.left() + 29.0, rect.center().y), vec2(26.0, 26.0));
        draw_logo(&p, logo, t);
        let g1 = p.layout_no_wrap("SiR".into(), bold(14.0), TEXT);
        let x = logo.right() + 10.0;
        let w1 = g1.size().x;
        p.galley(pos2(x, rect.center().y - g1.size().y / 2.0), g1, TEXT);
        p.text(pos2(x + w1 + 4.0, rect.center().y), Align2::LEFT_CENTER, "RGB Commander", font(14.0), TEXT2);

        // Window controls (right edge), then power, brightness.
        let mut right = rect.right();
        for (i, kind) in ["close", "max", "min"].iter().enumerate() {
            let r = Rect::from_min_max(pos2(right - 46.0, rect.top()), pos2(right, rect.bottom() - 1.0));
            right -= 46.0;
            let resp = ui.interact(r, Id::unique(("winctl", i)), Sense::click());
            let hov = resp.hovered();
            if hov { p.rect_filled(r, 0, if *kind == "close" { Color32::from_rgb(0xe8, 0x11, 0x23) } else { Color32::from_rgb(0x1c, 0x20, 0x30) }); }
            let c = r.center();
            let s = Stroke::new(1.1, if hov { Color32::WHITE } else { TEXT2 });
            match *kind {
                "close" => { p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s); p.line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], s); }
                "max" => {
                    if self.maximized { p.rect_stroke(Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(8.0, 8.0)), 1, s, StrokeKind::Middle); p.line_segment([c + vec2(-3.0, -5.0), c + vec2(5.0, -5.0)], s); p.line_segment([c + vec2(5.0, -5.0), c + vec2(5.0, 3.0)], s); }
                    else { p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 1, s, StrokeKind::Middle); }
                }
                _ => { p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], s); }
            }
            let tip = match *kind { "close" => if self.sbool("closeToTray") { "Close to tray" } else { "Close" }, "max" => "Maximize", _ => "Minimize" };
            if resp.clone().on_hover_text(tip).clicked() {
                let ctx = ui.ctx().clone();
                match *kind {
                    "close" => ctx.send_viewport_cmd(ViewportCommand::Close),
                    "max" => ctx.send_viewport_cmd(ViewportCommand::Maximized(!self.maximized)),
                    _ => { if self.sbool("minimizeToTray") { self.hide(&ctx); } else { ctx.send_viewport_cmd(ViewportCommand::Minimized(true)); } }
                }
            }
        }
        let kb = self.st["keybinds"].clone();
        let hk = self.sbool("hotkeys");
        let kbt = |k: &str| if hk { kb[k].as_str().filter(|s| !s.is_empty()).map(|s| format!(" ({})", kbd_text(s))).unwrap_or_default() } else { String::new() };
        // Power button.
        right -= 14.0;
        let power = self.sbool("power");
        let pr = Rect::from_center_size(pos2(right - 17.0, rect.center().y), vec2(34.0, 34.0));
        right = pr.left();
        let resp = ui.interact(pr, Id::unique("power"), Sense::click());
        if power { p.circle_filled(pr.center(), 25.0, alpha(OK, 0.08)); p.circle_filled(pr.center(), 20.0, alpha(OK, 0.12)); }
        p.circle(pr.center(), 17.0, if resp.hovered() { HOVER } else { PANEL2 }, Stroke::new(1.0, LINE2));
        p.text(pr.center(), Align2::CENTER_CENTER, icon::POWER, font(16.0), if power { OK } else { TEXT3 });
        if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
        if resp.on_hover_text(format!("Lights on / off{}", kbt("power"))).clicked() { self.st["settings"]["power"] = json!(!power); self.call("power:set", json!(!power)); }
        // Master brightness.
        right -= 14.0;
        let mut b = self.prof()["brightness"].as_f64().unwrap_or(100.0);
        let area = Rect::from_min_max(pos2(right - 196.0, rect.top()), pos2(right, rect.bottom()));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.label(RichText::new(icon::SUN_FILL).font(font(15.0)).color(TEXT2));
        let r = slider(&mut child, &mut b, 0.0, 100.0, 1.0, 124.0, accent());
        child.label(RichText::new(format!("{}%", b.round())).font(font(13.0)).color(TEXT2));
        let r = r.on_hover_text(format!("Master brightness{}", if hk { kb["brightUp"].as_str().filter(|s| !s.is_empty()).map(|u| format!(" ({} / {})", kbd_text(u), kbd_text(kb["brightDown"].as_str().unwrap_or("")))).unwrap_or_default() } else { String::new() }));
        if r.changed() { self.st["profile"]["brightness"] = json!(b.round()); self.call("profile:set", json!({ "brightness": b.round() })); }

        // Profile pill in the middle.
        let active = self.st["activeProfile"].as_str().unwrap_or("").to_string();
        let f = semi(13.0);
        let tw = p.layout_no_wrap(active.clone(), f.clone(), TEXT).size().x;
        let pill = Rect::from_center_size(rect.center(), vec2(tw + 58.0, 32.0));
        let resp = ui.interact(pill, Id::unique("profile-pill"), Sense::click());
        p.rect(pill, 16, if resp.hovered() { PANEL2 } else { PANEL }, Stroke::new(1.0, LINE2), StrokeKind::Inside);
        let dot = pos2(pill.left() + 16.0, pill.center().y);
        p.circle_filled(dot, 8.0, accent_a(0.18));
        p.circle_filled(dot, 4.0, accent());
        p.text(pos2(dot.x + 12.0, pill.center().y), Align2::LEFT_CENTER, &active, f, TEXT);
        p.text(pos2(pill.right() - 14.0, pill.center().y), Align2::CENTER_CENTER, icon::CHEVRON_DOWN, font(10.0), TEXT3);
        if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
        let tip = if hk { kb["nextProfile"].as_str().filter(|s| !s.is_empty()).map(|n| format!("Active profile ({} / {})", kbd_text(kb["prevProfile"].as_str().unwrap_or("")), kbd_text(n))).unwrap_or("Active profile".into()) } else { "Active profile".into() };
        let resp = resp.on_hover_text(tip);
        let names: Vec<String> = self.st["profiles"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        egui::Popup::menu(&resp).width(pill.width().max(200.0)).show(|ui| {
            for n in &names {
                if ui.selectable_label(*n == active, n).clicked() { self.call("profiles:activate", json!(n)); }
            }
        });
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(rect, 0, BG2);
        p.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.0, LINE));
        let mut y = rect.top() + 14.0;
        for (page, label, glyph) in PAGES {
            let r = Rect::from_min_size(pos2(rect.left() + 10.0, y), vec2(rect.width() - 20.0, 40.0));
            y += 44.0;
            let resp = ui.interact(r, Id::unique(("nav", label)), Sense::click());
            let on = self.page == page;
            // Current page: a quiet solid pill with a hairline edge, a short accent marker inside it
            // and the icon in the accent colour. Hover is a fainter pill.
            if on {
                p.rect(r, 9, Color32::from_rgb(0x1a, 0x1e, 0x2c), Stroke::new(1.0, Color32::from_rgb(0x26, 0x2b, 0x3d)), StrokeKind::Inside);
                let bar = Rect::from_center_size(pos2(r.left() + 5.0, r.center().y), vec2(3.0, 16.0));
                p.rect_filled(bar, 1.5, accent());
            } else if resp.hovered() {
                p.rect_filled(r, 9, Color32::from_rgb(0x15, 0x18, 0x23));
            }
            let fg = if on || resp.hovered() { TEXT } else { TEXT2 };
            p.text(pos2(r.left() + 24.0, r.center().y), Align2::CENTER_CENTER, glyph, font(16.0), if on { accent() } else { fg });
            p.text(pos2(r.left() + 44.0, r.center().y), Align2::LEFT_CENTER, label, semi(13.0), fg);
            if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
            if resp.clicked() { self.go(page); }
        }
        // Connection box at the bottom.
        let s = &self.st["status"];
        let (ok, connecting) = (s["connected"].as_bool().unwrap_or(false), s["connecting"].as_bool().unwrap_or(true));
        let r = Rect::from_min_max(pos2(rect.left() + 10.0, rect.bottom() - 66.0), pos2(rect.right() - 10.0, rect.bottom() - 14.0));
        let resp = ui.interact(r, Id::unique("conn"), Sense::click());
        p.rect(r, 10, PANEL, Stroke::new(1.0, LINE), StrokeKind::Inside);
        let led = if ok { OK } else if connecting { WARN } else { BAD };
        let c = pos2(r.left() + 17.0, r.center().y);
        p.circle_filled(c, 8.0, alpha(led, 0.2));
        p.circle_filled(c, 4.5, led);
        let title = if ok { "Connected" } else if connecting { "Connecting…" } else { "Disconnected" };
        let sub = if ok { format!("Built-in drivers · {} loaded", s["drivers"].as_array().map(|a| a.len()).unwrap_or(0)) } else { s["error"].as_str().filter(|e| !e.is_empty()).unwrap_or("Scanning hardware…").to_string() };
        p.text(pos2(c.x + 14.0, r.center().y - 8.0), Align2::LEFT_CENTER, title, semi(12.0), TEXT);
        let sub_g = p.layout(sub, font(11.0), TEXT3, r.width() - 40.0);
        p.galley(pos2(c.x + 14.0, r.center().y + 1.0), sub_g, TEXT3);
        if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
        if resp.clicked() { self.go(Page::Settings); }
    }

    pub fn go(&mut self, page: Page) {
        if self.page == page { return; }
        self.page = page;
        self.auto_at = None;
        if page == Page::Hardware && self.hw.is_none() && !self.hw_busy { self.scan_hardware(); }
    }
    pub fn scan_hardware(&mut self) { self.hw_busy = true; self.spawn("hardware:scan", Value::Null, Tag::HwScan); }

    fn status_bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(rect, 0, BG2);
        p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, LINE));
        let devs = self.devices();
        let leds: u64 = devs.iter().map(|d| d["ledCount"].as_u64().unwrap_or(0)).sum();
        let fps = self.st["status"]["fps"].as_u64().unwrap_or(0);
        let parts = [format!("{} device{}", devs.len(), if devs.len() == 1 { "" } else { "s" }), format!("{leds} LEDs"), format!("{fps} fps")];
        let mut x = rect.left() + 14.0;
        for (i, t) in parts.iter().enumerate() {
            if i > 0 { p.line_segment([pos2(x, rect.center().y - 6.0), pos2(x, rect.center().y + 6.0)], Stroke::new(1.0, LINE2)); x += 12.0; }
            let r = p.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, t, font(11.5), TEXT3);
            x = r.right() + 12.0;
        }
        let mut rx = rect.right() - 14.0;
        let kb = &self.st["keybinds"];
        if self.sbool("hotkeys") {
            if let Some(k) = kb["power"].as_str().filter(|s| !s.is_empty()) {
                let r = p.text(pos2(rx, rect.center().y), Align2::RIGHT_CENTER, format!("{} toggles lights", kbd_text(k)), font(11.5), TEXT3);
                rx = r.left() - 14.0;
            }
        }
        let a = &self.st["audio"];
        if a["active"].as_bool().unwrap_or(false) {
            p.text(pos2(rx, rect.center().y), Align2::RIGHT_CENTER, format!("● Listening: {}", a["device"]["name"].as_str().unwrap_or("audio")), font(11.5), OK);
        }
    }

    fn draw_toasts(&mut self, ctx: &egui::Context) {
        self.toasts.retain(|t| t.at.elapsed() < Duration::from_millis(2900));
        if self.toasts.is_empty() { return; }
        let screen = ctx.content_rect();
        let mut bottom = screen.bottom() - 42.0;
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("toasts")));
        for t in self.toasts.iter().rev() {
            let age = t.at.elapsed().as_secs_f32();
            let a = if age < 0.2 { age / 0.2 } else if age > 2.6 { (2.9 - age) / 0.3 } else { 1.0 }.clamp(0.0, 1.0);
            let galley = painter.layout(t.text.clone(), semi(13.0), alpha(TEXT, a), 420.0);
            let size = galley.size() + vec2(32.0, 20.0);
            let r = Rect::from_min_size(pos2(screen.right() - 18.0 - size.x, bottom - size.y + (1.0 - a) * 8.0), size);
            painter.rect_filled(r.translate(vec2(0.0, 10.0)).expand(4.0), 14, Color32::from_black_alpha((60.0 * a) as u8));
            painter.rect(r, 10, alpha(Color32::from_rgb(0x1d, 0x22, 0x34), a), Stroke::new(1.0, alpha(if t.error { BAD } else { LINE2 }, if t.error { 0.5 * a } else { a })), StrokeKind::Inside);
            painter.galley(r.min + vec2(16.0, 10.0), galley, TEXT);
            bottom = r.top() - 8.0;
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    fn draw_modal(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.modal.take() else { return };
        let mut close = false;
        let wide = matches!(m, Modal::PickGame { .. });
        let frame = egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE2)).corner_radius(14).inner_margin(Margin::same(20))
            .shadow(egui::epaint::Shadow { offset: [0, 20], blur: 60, spread: 0, color: Color32::from_black_alpha(150) });
        let resp = egui::Modal::new(Id::unique("modal")).frame(frame).backdrop_color(Color32::from_rgba_unmultiplied(5, 6, 10, 166)).show(ctx, |ui| {
            ui.set_width(if wide { 520.0 } else { 360.0 });
            ui.spacing_mut().item_spacing.y = 14.0;
            match &mut m {
                Modal::Prompt { title, value, ok, act, focus } => {
                    ui.label(RichText::new(title.as_str()).font(semi(14.0)).color(TEXT));
                    let r = text_input(ui, value, ui.available_width(), "");
                    if *focus { r.request_focus(); *focus = false; }
                    if value.chars().count() > 40 { *value = value.chars().take(40).collect(); }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let mut done = None;
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if button(ui, ok, Btn::Primary, false).clicked() { done = Some(true); }
                            if button(ui, "Cancel", Btn::Ghost, false).clicked() { done = Some(false); }
                        });
                    });
                    if enter { done = Some(true); }
                    if let Some(yes) = done {
                        close = true;
                        let v = value.trim().to_string();
                        if yes && !v.is_empty() {
                            match act {
                                PromptAct::Rename(from) => { if v != *from { self.spawn("profiles:rename", json!({ "from": from, "to": v }), Tag::Renamed); } }
                                PromptAct::Duplicate(from) => self.spawn("profiles:create", json!({ "name": v, "copyFrom": from }), Tag::Toast(String::new())),
                                PromptAct::New => { let cur = self.st["activeProfile"].clone(); self.spawn("profiles:create", json!({ "name": v, "copyFrom": cur }), Tag::Toast(format!("Created “{v}” from the current profile"))); }
                            }
                        }
                    }
                }
                Modal::Confirm { title, text, ok, act } => {
                    ui.label(RichText::new(title.as_str()).font(semi(14.0)).color(TEXT));
                    text2(ui, text);
                    let mut done = None;
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if button(ui, ok, Btn::Danger, false).clicked() { done = Some(true); }
                            if button(ui, "Cancel", Btn::Ghost, false).clicked() { done = Some(false); }
                        });
                    });
                    if let Some(yes) = done {
                        close = true;
                        if yes {
                            match act {
                                ConfirmAct::DeleteProfile(n) => self.call("profiles:delete", json!(n)),
                                ConfirmAct::RemoveGame(i) => {
                                    let mut rules = self.st["settings"]["appProfiles"].as_array().cloned().unwrap_or_default();
                                    if *i < rules.len() { rules.remove(*i); }
                                    self.set_setting("appProfiles", json!(rules));
                                }
                            }
                        }
                    }
                }
                Modal::PickGame { .. } => { if games::pick_modal(self, ui, &mut m) { close = true; } }
            }
        });
        if resp.should_close() && !ctx.input(|i| i.pointer.any_click()) { close = true; }
        if resp.should_close() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { close = true; }
        if !close { self.modal = Some(m); }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pump(ctx);
        self.snapshot(ctx);
        self.window_state(ctx);
        if let Some((id, _)) = &self.capture { let id = id.clone(); settings::capture_keys(self, ctx, &id); }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = self.time();
        self.last_t = t;
        egui::Panel::top("title").exact_size(52.0).frame(egui::Frame::NONE).show(ui, |ui| self.title_bar(ui));
        egui::Panel::bottom("status").exact_size(28.0).frame(egui::Frame::NONE).show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("nav").exact_size(200.0).resizable(false).frame(egui::Frame::NONE).show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG)).show(ui, |ui| {
            let page = self.page;
            if page == Page::Lighting {
                egui::Frame::NONE.inner_margin(Margin { left: 22, right: 22, top: 18, bottom: 18 }).show(ui, |ui| lighting::show(self, ui));
            } else {
                let mut sa = egui::ScrollArea::vertical().id_salt(("page", page as u8)).auto_shrink([false, false]);
                if let Some(y) = self.snap_scroll.take() { sa = sa.vertical_scroll_offset(y); }
                sa.show(ui, |ui| {
                    egui::Frame::NONE.inner_margin(Margin { left: 22, right: 22, top: 18, bottom: 22 }).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match page {
                            Page::Devices => devices::show(self, ui),
                            Page::Profiles => profiles::show(self, ui),
                            Page::Games => games::show(self, ui),
                            Page::Schedule => schedule::show(self, ui),
                            Page::Hardware => hardware::show(self, ui),
                            Page::Settings => settings::show(self, ui),
                            Page::Lighting => {}
                        }
                    });
                });
            }
        });
        self.draw_modal(&ctx);
        self.draw_toasts(&ctx);
        self.resize_edges(ui);
        // Previews animate at about 30 fps while the window is on screen.
        if !self.hidden && !self.minimized && matches!(self.page, Page::Lighting | Page::Profiles | Page::Games | Page::Schedule) {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] { [BG.r() as f32 / 255.0, BG.g() as f32 / 255.0, BG.b() as f32 / 255.0, 1.0] }
    fn persist_egui_memory(&self) -> bool { false }
}

// ------------------------------------------------------------------ helpers shared by the pages
/// Synthetic audio so reactive effects animate in previews.
pub fn fake_audio(t: f32) -> effects::Audio {
    let beat = (t * 2.0).floor() as u64;
    let pulse = (-((t * 2.0) % 1.0) * 5.0).exp();
    let bands = (0..16).map(|i| ((0.75 - i as f32 / 22.0) * (0.55 + 0.45 * (t * 3.0 + i as f32 * 0.9).sin()) * (0.6 + 0.4 * pulse)).max(0.0)).collect();
    effects::Audio { bands, level: 0.35 + 0.45 * pulse, bass: pulse, mid: 0.4 + 0.2 * (t * 2.0).sin(), treble: 0.3, beat_id: beat }
}
pub fn fake_screen(t: f32) -> effects::Screen {
    let cols = (0..16).map(|i| effects::hsv(i as f32 / 24.0 + t * 0.03, 0.7, 0.9)).collect();
    effects::Screen { avg: effects::hsv(t * 0.03, 0.6, 0.8), cols }
}

pub fn gradient_v(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut m = egui::epaint::Mesh::default();
    m.colored_vertex(rect.left_top(), top); m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.right_bottom(), bottom); m.colored_vertex(rect.left_bottom(), bottom);
    m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

/// The brand mark: a rainbow ring (slowly cycling hue) around a dark square.
fn draw_logo(p: &egui::Painter, rect: Rect, t: f32) {
    let c = rect.center();
    let n = 36;
    let mut m = egui::epaint::Mesh::default();
    let r = rect.width() / 2.0;
    m.colored_vertex(c, Color32::WHITE);
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let k = i as f32 / n as f32 * 7.0;
        let (i0, f) = ((k.floor() as usize) % 7, k.fract());
        let mut col = mix(RAINBOW[i0], RAINBOW[(i0 + 1) % 7], f);
        col = rotate_hue(col, t * 0.08);
        // A rounded-square outline approximated by a superellipse.
        let (cx, cy) = (a.cos(), a.sin());
        let e = 4.0;
        let s = 1.0 / ((cx.abs().powf(e) + cy.abs().powf(e)).powf(1.0 / e));
        m.colored_vertex(c + vec2(cx, cy) * r * s, col);
    }
    for i in 1..=n as u32 { m.add_triangle(0, i, i + 1); }
    // The centre is covered by the inner square.
    p.add(egui::Shape::mesh(m));
    p.rect_filled(Rect::from_center_size(c, vec2(14.0, 14.0)), 4, Color32::from_rgb(0x0d, 0x0f, 0x17));
}

fn rotate_hue(c: Color32, turns: f32) -> Color32 {
    let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut h = (if d == 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 }) / 6.0;
    h = (h + turns).rem_euclid(1.0);
    let s = if max == 0.0 { 0.0 } else { d / max };
    rgbf(effects::hsv(h, s, max))
}
