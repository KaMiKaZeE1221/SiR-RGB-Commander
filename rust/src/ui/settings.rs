//! Settings page: hardware and network lights, performance, startup and window, hotkeys, updates, about.

use eframe::egui::{self, vec2, Align2, Color32, CursorIcon, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::lighting::color_swatch_picker;
use super::theme::*;
use eframe::egui::pos2;
use super::{App, Tag};

const KB_ACTIONS: [(&str, &str); 6] = [
    ("power", "Lights on / off"), ("brightUp", "Brightness +10%"), ("brightDown", "Brightness −10%"),
    ("nextProfile", "Next profile"), ("prevProfile", "Previous profile"), ("profileDigits", "Jump to profile 1–9 (modifiers + number)"),
];

fn group(ui: &mut Ui, w: f32, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(12).inner_margin(16).show(ui, |ui| {
            ui.set_width(w - 32.0);
            ui.spacing_mut().item_spacing.y = 14.0;
            h3(ui, title);
            add(ui);
        });
    });
}

/// A setting row: bold title and grey description on the left, control on the right (`.srow`).
fn srow(ui: &mut Ui, title: &str, sub: &str, ctl_w: f32, ctl: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let w = (ui.available_width() - ctl_w - 20.0).max(120.0);
        ui.allocate_ui_with_layout(vec2(w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(title).font(semi(13.0)).color(TEXT));
            if !sub.is_empty() { ui.add(egui::Label::new(RichText::new(sub).font(font(12.0)).color(TEXT3)).wrap()); }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), ctl);
    });
}

fn sw_row(app: &mut App, ui: &mut Ui, key: &str, title: &str, sub: &str) {
    let mut on = app.sbool(key);
    srow(ui, title, sub, 40.0, |ui| { if switch(ui, &mut on, false) { app.set_setting(key, json!(on)); } });
}

const CATS: [(&str, &str, &str); 7] = [
    (icon::CPU, "Devices", "Connection and drivers"),
    (icon::LAMP, "Network lights", "Wi-Fi lights, Hue, Nanoleaf"),
    (icon::LIGHTNING, "Performance", "Frame rate and accent colour"),
    (icon::DISPLAY, "Startup & window", "Sign-in, tray and exit"),
    (icon::KEYBOARD, "Hotkeys", "Global shortcuts"),
    (icon::DOWNLOAD, "Updates", "Version and releases"),
    (icon::GEAR, "About", "Settings folder"),
];

pub fn show(app: &mut App, ui: &mut Ui) {
    h2(ui, "Settings", "Connection, performance and startup behaviour.");
    ui.add_space(18.0);
    let id = egui::Id::unique("settings-cat");
    let mut cat: usize = ui.ctx().data_mut(|d| *d.get_persisted_mut_or_default::<usize>(id)).min(CATS.len() - 1);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        // Category list.
        ui.allocate_ui_with_layout(vec2(230.0, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(230.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, (g, title, sub)) in CATS.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(230.0, 50.0), Sense::click());
                let on = i == cat;
                let p = ui.painter();
                if on { p.rect(r, 10, PANEL, Stroke::new(1.0, LINE2), StrokeKind::Inside); p.rect_filled(Rect::from_center_size(pos2(r.left() + 5.0, r.center().y), vec2(3.0, 18.0)), 1.5, accent()); }
                else if resp.hovered() { p.rect_filled(r, 10, Color32::from_rgb(0x12, 0x14, 0x1e)); }
                p.text(pos2(r.left() + 26.0, r.center().y), Align2::CENTER_CENTER, *g, font(16.0), if on { accent() } else { TEXT2 });
                p.text(pos2(r.left() + 46.0, r.center().y - 8.0), Align2::LEFT_CENTER, *title, semi(13.0), if on || resp.hovered() { TEXT } else { TEXT2 });
                p.text(pos2(r.left() + 46.0, r.center().y + 9.0), Align2::LEFT_CENTER, *sub, font(11.5), TEXT3);
                if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
                if resp.clicked() { cat = i; }
            }
        });
        let w = ui.available_width().min(860.0);
        match cat { 0 => hardware(app, ui, w), 1 => network(app, ui, w), 2 => performance(app, ui, w), 3 => startup(app, ui, w), 4 => hotkeys(app, ui, w), 5 => updates(app, ui, w), _ => about(app, ui, w) }
    });
    ui.ctx().data_mut(|d| d.insert_persisted(id, cat));
}

fn hardware(app: &mut App, ui: &mut Ui, w: f32) {
    group(ui, w, "Devices", |ui| {
        let st = app.st["status"].clone();
        let n = app.devices().len();
        let sub = if st["connected"].as_bool().unwrap_or(false) { format!("{n} devices under control") } else { st["error"].as_str().filter(|e| !e.is_empty()).unwrap_or("Scanning…").to_string() };
        srow(ui, "Status", &sub, 130.0, |ui| { if button(ui, "Rescan devices", Btn::Ghost, true).clicked() { app.call("devices:rescan", Value::Null); } });
        let drivers: Vec<String> = st["drivers"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        srow(ui, "Built-in drivers", &drivers.join(" · "), 0.0, |_| {});
        sw_row(app, ui, "autoReconnect", "Reconnect automatically", "Rescan when a supported device is plugged in or removed, and after the PC wakes from sleep");
        let errs: Vec<String> = st["errors"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        if !errs.is_empty() {
            egui::Frame::new().fill(alpha(WARN, 0.08)).stroke(Stroke::new(1.0, alpha(WARN, 0.25))).corner_radius(8).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(errs.join("\n")).font(font(12.0)).color(Color32::from_rgb(0xff, 0xd0, 0x8a)));
            });
        }
    });
}

fn network(app: &mut App, ui: &mut Ui, w: f32) {
    group(ui, w, "Network lights", |ui| {
        sw_row(app, ui, "networkLights", "Network lights", "Find WLED, WiZ, LIFX, Yeelight, Govee and Elgato Light Strip lights on your home network and control them with your PC lighting. Off by default, so the lights in your room are only taken over when you want that.");
        let cur = app.settings()["networkHosts"].as_str().unwrap_or("").to_string();
        srow(ui, "Network light addresses", "Optional. IP addresses of lights that are not found automatically, separated by commas, for example 192.168.1.40, 192.168.1.41", 240.0, |ui| {
            let k = "networkHosts".to_string();
            let mut s = app.edits.get(&k).cloned().unwrap_or(cur.clone());
            let r = text_input(ui, &mut s, 240.0, "192.168.1.40");
            if r.changed() { app.edits.insert(k.clone(), s.clone()); }
            if r.lost_focus() { app.edits.remove(&k); if s != cur { app.set_setting("networkHosts", json!(s)); } }
        });
        let paired = app.settings()["networkPaired"].as_array().cloned().unwrap_or_default();
        let mut sub = "These need pairing once. Press the link button on the Hue bridge, or hold the Nanoleaf power button for 5-7 seconds until it flashes, then click Pair within 30 seconds.".to_string();
        if !paired.is_empty() {
            sub += &format!(" Paired: {}.", paired.iter().map(|p| format!("{} {}", if p["kind"] == "hue" { "Hue bridge" } else { "Nanoleaf" }, p["ip"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(", "));
        }
        if !app.pair_msg.is_empty() { sub += &format!("\n{}", app.pair_msg); }
        srow(ui, "Philips Hue and Nanoleaf", &sub, 140.0, |ui| {
            if !paired.is_empty() && button(ui, "Forget", Btn::Ghost, true).clicked() { app.call("network:forget", Value::Null); }
            if button(ui, "Pair", Btn::Ghost, true).clicked() { app.pair_msg = "Looking for Hue bridges and Nanoleaf lights…".into(); app.spawn("network:pair", Value::Null, Tag::Pair); }
        });
    });
}

fn performance(app: &mut App, ui: &mut Ui, w: f32) {
    group(ui, w, "Performance & appearance", |ui| {
        let fps = app.settings()["fps"].as_i64().unwrap_or(30);
        srow(ui, "Frame rate", "Higher is smoother; lower uses less CPU and bus time", 120.0, |ui| {
            let opts: Vec<(i64, String)> = [15, 20, 30, 45, 60].iter().map(|f| (*f, format!("{f} fps"))).collect();
            if let Some(v) = select(ui, "fps", &fps, &opts, 110.0) { app.set_setting("fps", json!(v)); }
        });
        let ac = hex(app.settings()["accent"].as_str().unwrap_or("#7c5cff")).unwrap_or(accent());
        srow(ui, "Accent color", "Interface highlight color", 40.0, |ui| {
            let (_, picked) = color_swatch_picker(app, ui, "accent", ac, false);
            if let Some(c) = picked { app.set_setting("accent", json!(to_hex(c))); }
        });
    });
}

fn startup(app: &mut App, ui: &mut Ui, w: f32) {
    group(ui, w, "Startup & window", |ui| {
        sw_row(app, ui, "launchAtLogin", "Launch at Windows sign-in", "Apply your lighting automatically when you log in");
        sw_row(app, ui, "startMinimized", "Start minimized to tray", "Run quietly in the notification area");
        sw_row(app, ui, "closeToTray", "Close button keeps running in tray", "Effects keep playing when the window is closed");
        sw_row(app, ui, "minimizeToTray", "Minimize to tray", "The minimize button hides the window to the tray icon instead of the taskbar");
        let cur = app.settings()["onExit"].as_str().unwrap_or("keep").to_string();
        srow(ui, "When the app quits", "What your devices should do after exit", 190.0, |ui| {
            if let Some(v) = select_str(ui, "onExit", &cur, &[("keep", "Keep last colors"), ("hardware", "Switch to hardware rainbow"), ("off", "Turn lights off")], 180.0) { app.set_setting("onExit", json!(v)); }
        });
    });
}

fn hotkeys(app: &mut App, ui: &mut Ui, w: f32) {
    group(ui, w, "Hotkeys", |ui| {
        sw_row(app, ui, "hotkeys", "Global hotkeys", "Work from any app, even when this window is hidden");
        let kb = app.st["keybinds"].clone();
        let failed: Vec<String> = app.st["hotkeyFailures"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        for (id, label) in KB_ACTIONS {
            ui.add_space(-6.0);
            let row_w = ui.available_width();
            let (row, _) = ui.allocate_exact_size(vec2(row_w, 40.0), Sense::hover());
            ui.painter().line_segment([row.left_top(), row.right_top()], Stroke::new(1.0, LINE));
            ui.painter().text(row.left_center(), Align2::LEFT_CENTER, label, font(13.0), TEXT);
            if failed.iter().any(|f| f == id) {
                let lw = ui.painter().layout_no_wrap(label.to_string(), font(13.0), TEXT).size().x;
                ui.painter().text(pos2(row.left() + lw + 10.0, row.center().y), Align2::LEFT_CENTER, "already used by another app", semi(12.0), WARN);
            }
            let capturing = app.capture.as_ref().map(|(c, _)| c == id).unwrap_or(false);
            let r = Rect::from_min_size(pos2(row.right() - 220.0, row.center().y - 15.0), vec2(220.0, 30.0));
            let resp = ui.interact(r, egui::Id::unique(("kb", id)), Sense::click());
            let p = ui.painter();
            p.rect(r, 8, if resp.hovered() || capturing { PANEL2 } else { INPUT }, Stroke::new(1.0, if capturing { accent() } else { LINE2 }), StrokeKind::Inside);
            let digits = id == "profileDigits";
            let text = match &app.capture {
                Some((c, last)) if c == id => if digits { last.as_ref().map(|m| format!("{} + 1…9", kbd_text(m))).unwrap_or("Hold modifiers, e.g. Ctrl + Alt".into()) } else { ui.input(|i| mods_text(&i.modifiers)).map(|m| format!("{m} + …")).unwrap_or("Press keys…".into()) },
                _ => match kb[id].as_str().filter(|s| !s.is_empty()) { Some(a) => format!("{}{}", kbd_text(a), if digits { " + 1…9" } else { "" }), None => "Not set".into() },
            };
            let col = if capturing { accent() } else if kb[id].as_str().unwrap_or("").is_empty() { TEXT3 } else { TEXT };
            p.text(r.center(), Align2::CENTER_CENTER, text, semi(12.5), col);
            if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
            if resp.on_hover_text("Click to change").clicked() && !capturing {
                app.capture = Some((id.to_string(), None));
                app.call("hotkeys:suspend", json!(true));
            }
        }
        ui.horizontal(|ui| {
            if button(ui, "Restore defaults", Btn::Ghost, true).clicked() { app.call("settings:set", json!({ "keybinds": {} })); }
        });
        muted(ui, "Click a shortcut, then press the new keys. Esc cancels, Backspace removes the shortcut.");
    });
}

fn mods_text(m: &egui::Modifiers) -> Option<String> {
    let mut v = vec![];
    if m.ctrl { v.push("Ctrl"); }
    if m.alt { v.push("Alt"); }
    if m.shift { v.push("Shift"); }
    if v.is_empty() { None } else { Some(v.join(" + ")) }
}
fn mods_acc(m: &egui::Modifiers) -> Vec<&'static str> {
    let mut v = vec![];
    if m.ctrl { v.push("CommandOrControl"); }
    if m.alt { v.push("Alt"); }
    if m.shift { v.push("Shift"); }
    v
}
fn key_name(k: Key) -> Option<String> {
    use Key::*;
    let s = match k {
        ArrowUp => "Up", ArrowDown => "Down", ArrowLeft => "Left", ArrowRight => "Right", Space => "Space", Plus => "Plus", Minus => "Minus", Equals => "Equal",
        Home => "Home", End => "End", PageUp => "PageUp", PageDown => "PageDown", Insert => "Insert", Comma => "Comma", Period => "Period", Slash => "Slash",
        Backtick => "Backquote", Semicolon => "Semicolon", OpenBracket => "BracketLeft", CloseBracket => "BracketRight", Backslash => "Backslash", Quote => "Quote",
        Enter => "Enter", Tab => "Tab",
        _ => { let n = k.name(); return if n.len() <= 3 { Some(n.to_string()) } else { None }; }
    };
    Some(s.to_string())
}

/// Reads the keys for the shortcut being changed (called every frame while capturing).
pub fn capture_keys(app: &mut App, ctx: &egui::Context, id: &str) {
    let digits = id == "profileDigits";
    let (events, mods) = ctx.input(|i| (i.events.clone(), i.modifiers));
    let mut finish: Option<Option<String>> = None; // Some(None) = cancel, Some(Some("")) = clear
    for e in events {
        if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
            match key {
                Key::Escape => { finish = Some(None); break; }
                Key::Backspace | Key::Delete => { finish = Some(Some(String::new())); break; }
                _ if digits => {}
                k => {
                    let Some(name) = key_name(k) else { continue };
                    let m = mods_acc(&modifiers);
                    let fkey = name.starts_with('F') && name.len() > 1 && name[1..].chars().all(|c| c.is_ascii_digit());
                    if m.is_empty() && !fkey { continue; } // a bare letter would block typing in every app
                    let mut parts: Vec<String> = m.iter().map(|s| s.to_string()).collect();
                    parts.push(name);
                    finish = Some(Some(parts.join("+")));
                    break;
                }
            }
        }
    }
    if digits && finish.is_none() {
        let m = mods_acc(&mods);
        if let Some((_, last)) = app.capture.as_mut() {
            if !m.is_empty() { *last = Some(m.join("+")); }
            else if let Some(l) = last.clone() { finish = Some(Some(l)); }
        }
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(30));
    let Some(res) = finish else { return };
    app.capture = None;
    if let Some(acc) = res {
        let mut kb = app.st["keybinds"].as_object().cloned().unwrap_or_default();
        if !acc.is_empty() { for (k, v) in kb.iter_mut() { if k != id && v.as_str() == Some(&acc) { *v = json!(""); } } }
        kb.insert(id.to_string(), json!(acc));
        app.st["keybinds"] = Value::Object(kb.clone());
        app.call("settings:set", json!({ "keybinds": kb }));
    }
    app.call("hotkeys:suspend", json!(false));
}

fn upd_text(app: &App) -> String {
    let Some(u) = &app.update else { return "Not checked yet".into() };
    if let Some(b) = u["busy"].as_str() {
        if let Some((d, t)) = app.update_progress.filter(|(_, t)| *t > 0.0) { return format!("{b} {:.1} / {:.1} MB", d / 1048576.0, t / 1048576.0); }
        return b.into();
    }
    if u["ok"] == json!(false) { return u["error"].as_str().unwrap_or("Update check failed").into(); }
    if u["updateAvailable"] == json!(true) { format!("Version {} is available{}", u["latestVersion"].as_str().unwrap_or(""), if u["prerelease"] == json!(true) { " (pre-release)" } else { "" }) }
    else { "You have the latest version".into() }
}

fn updates(app: &mut App, ui: &mut Ui, w: f32) {
    group(ui, w, "Updates", |ui| {
        sw_row(app, ui, "checkUpdates", "Check for updates at startup", "Looks for a newer release on GitHub a few seconds after the app starts");
        let busy = app.update.as_ref().map(|u| u["busy"].is_string()).unwrap_or(false);
        let avail = app.update.as_ref().map(|u| u["updateAvailable"] == json!(true)).unwrap_or(false);
        ui.horizontal(|ui| {
            let wl = (ui.available_width() - 290.0).max(140.0);
            ui.allocate_ui_with_layout(vec2(wl, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(format!("Version {}", app.st["version"].as_str().unwrap_or(""))).font(semi(13.0)).color(TEXT));
                ui.add(egui::Label::new(RichText::new(upd_text(app)).font(font(12.0)).color(TEXT3)).wrap());
                if let Some((d, t)) = app.update_progress.filter(|_| busy) {
                    let (r, _) = ui.allocate_exact_size(vec2(wl.min(260.0), 4.0), Sense::hover());
                    ui.painter().rect_filled(r, 2, Color32::from_white_alpha(20));
                    if t > 0.0 { ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * (d / t).clamp(0.0, 1.0) as f32, r.height())), 2, accent()); }
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if avail && !busy && button(ui, "Download & install", Btn::Primary, true).clicked() {
                    if let Some(u) = app.update.as_mut().filter(|u| u.is_object()) { let v = u["latestVersion"].as_str().unwrap_or("").to_string(); u["busy"] = json!(format!("Downloading {v}…")); }
                    app.update_progress = Some((0.0, 0.0));
                    app.spawn("update:install", Value::Null, Tag::UpdInstall);
                }
                if button_en(ui, "Check for updates", Btn::Ghost, true, !busy).clicked() {
                    app.update = Some(json!({ "busy": "Checking…" }));
                    app.spawn("update:check", Value::Null, Tag::UpdCheck);
                }
            });
        });
    });
}

fn about(app: &mut App, ui: &mut Ui, w: f32) {
    group(ui, w, "About", |ui| {
        ui.add(egui::Label::new(RichText::new(format!("SiR RGB Commander {} · beta. All hardware is driven by built-in drivers (USB HID, SMBus, display I2C, network and the Creative audio driver). No other RGB software is needed; profiles and settings are stored locally.", app.st["version"].as_str().unwrap_or(""))).font(font(13.0)).color(TEXT2)).wrap());
        ui.horizontal(|ui| {
            if button(ui, "Open settings folder", Btn::Ghost, true).clicked() { app.call("config:folder", Value::Null); }
            if button(ui, "Release notes", Btn::Ghost, true).clicked() { app.call("update:open", Value::Null); }
        });
    });
}
