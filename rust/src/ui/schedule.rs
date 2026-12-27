//! Schedule page: a daily time window that dims, turns off or swaps the lighting, and "when you're away".

use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, Rect, RichText, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::games::head;
use super::profiles::{profile_names, profile_strip};
use super::theme::*;
use super::App;

fn hm(t: &str) -> i64 { let mut it = t.split(':').map(|x| x.trim().parse::<i64>().unwrap_or(0)); let h = it.next().unwrap_or(0); let m = it.next().unwrap_or(0); h * 60 + m }
fn fmt_t(m: i64) -> String { format!("{:02}:{:02}", (m / 60) % 24, m % 60) }
fn fmt_dur(m: i64) -> String { if m >= 60 { format!("{} h{}", m / 60, if m % 60 > 0 { format!(" {} min", m % 60) } else { String::new() }) } else { format!("{m} min") } }
fn parse_time(s: &str) -> Option<String> {
    let s = s.trim();
    let (h, m) = s.split_once(':').or_else(|| if s.len() == 4 { Some(s.split_at(2)) } else { None })?;
    let (h, m) = (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?);
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// Local time now: (minutes since midnight, weekday with Sunday = 0).
fn now_local() -> (i64, i64) {
    unsafe {
        let mut st: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
        (st.wHour as i64 * 60 + st.wMinute as i64, st.wDayOfWeek as i64)
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    h2(ui, "Schedule", "Change the lighting by time of day, and turn it off when you step away.");
    ui.add_space(18.0);
    let s = app.settings().clone();
    let on = s["scheduleOn"].as_bool().unwrap_or(false);
    let act = s["scheduleAction"].as_str().unwrap_or("dim").to_string();
    let from = s["scheduleFrom"].as_str().unwrap_or("23:00").to_string();
    let to = s["scheduleTo"].as_str().unwrap_or("07:00").to_string();
    let days: Vec<i64> = s["scheduleDays"].as_array().map(|a| a.iter().filter_map(|v| v.as_i64()).collect()).unwrap_or((0..7).collect());
    let w = ui.available_width().min(980.0);
    ui.allocate_ui_with_layout(vec2(w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 14.0;
        egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(12).inner_margin(egui::Margin::symmetric(18, 16)).show(ui, |ui| {
            ui.set_width(w - 36.0);
            ui.spacing_mut().item_spacing.y = 14.0;
            let mut sw = on;
            head(ui, icon::MOON, on, "Daily schedule", "Every chosen day between two times. A game profile still takes over while its game runs.", |ui| {
                if switch(ui, &mut sw, false) { app.set_setting("scheduleOn", json!(sw)); }
            });
            let fade = if on { 1.0 } else { 0.45 };
            ui.scope(|ui| {
                ui.set_opacity(fade);
                timeline(ui, hm(&from), hm(&to), &act);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    for (label, key, cur) in [("FROM", "scheduleFrom", &from), ("TO", "scheduleTo", &to)] {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            ui.label(RichText::new(label).font(bold(10.5)).color(TEXT3));
                            let ek = format!("time:{key}");
                            let mut t = app.edits.get(&ek).cloned().unwrap_or_else(|| cur.to_string());
                            let r = ui.add(egui::TextEdit::singleline(&mut t).desired_width(90.0).font(mono(13.0)).margin(egui::Margin::symmetric(10, 7)));
                            if r.changed() { app.edits.insert(ek.clone(), t.clone()); }
                            if r.lost_focus() {
                                app.edits.remove(&ek);
                                match parse_time(&t) { Some(v) => { if v != *cur { app.set_setting(key, json!(v)); } } None => app.toast("Use a 24-hour time such as 23:00", true) }
                            }
                        });
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(RichText::new("DAYS").font(bold(10.5)).color(TEXT3));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let names = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
                            for (i, l) in ["S", "M", "T", "W", "T", "F", "S"].iter().enumerate() {
                                let dn = days.contains(&(i as i64));
                                let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                                let p = ui.painter();
                                if dn { p.circle_filled(r.center() + vec2(0.0, 3.0), 18.0, accent_a(0.2)); p.circle_filled(r.center(), 17.0, accent()); }
                                else { p.circle(r.center(), 16.5, INPUT, Stroke::new(1.0, LINE2)); }
                                p.text(r.center(), Align2::CENTER_CENTER, *l, bold(12.0), if dn { Color32::WHITE } else { TEXT3 });
                                if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
                                if resp.on_hover_text(names[i]).clicked() {
                                    let mut nd: Vec<i64> = if dn { days.iter().copied().filter(|x| *x != i as i64).collect() } else { let mut v = days.clone(); v.push(i as i64); v };
                                    nd.sort();
                                    app.set_setting("scheduleDays", json!(nd));
                                }
                            }
                        });
                    });
                });
                ui.label(RichText::new("DURING THAT TIME").font(bold(10.5)).color(TEXT3));
                let tw = (ui.available_width() - 20.0) / 3.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (id, g, title, sub) in [("dim", icon::SUN_FILL, "Dim", "Turn brightness down"), ("off", icon::MOON, "Lights off", "All software-controlled lights off"), ("profile", icon::LAYERS, "Profile", "Use a different profile")] {
                        let (r, resp) = ui.allocate_exact_size(vec2(tw, 96.0), Sense::click());
                        let sel = act == id;
                        let p = ui.painter();
                        if sel {
                            super::gradient_v(p, r, accent_a(0.18), accent_a(0.03));
                            rounded_mask(p, r, 12.0, PANEL);
                            p.rect_stroke(r, 12, Stroke::new(2.0, accent()), StrokeKind::Inside);
                        } else { p.rect(r, 12, INPUT, Stroke::new(1.0, if resp.hovered() { Color32::from_rgb(0x41, 0x4a, 0x68) } else { LINE2 }), StrokeKind::Inside); }
                        let ir = Rect::from_min_size(r.min + vec2(14.0, 14.0), vec2(34.0, 34.0));
                        p.rect_filled(ir, 10, if sel { accent() } else { Color32::from_rgb(0x1b, 0x1f, 0x30) });
                        p.text(ir.center(), Align2::CENTER_CENTER, g, font(17.0), if sel { Color32::WHITE } else { TEXT2 });
                        p.text(pos2(r.left() + 14.0, ir.bottom() + 8.0), Align2::LEFT_TOP, title, semi(14.0), TEXT);
                        p.text(pos2(r.left() + 14.0, ir.bottom() + 27.0), Align2::LEFT_TOP, sub, font(11.5), TEXT3);
                        if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
                        if resp.clicked() && !sel { app.set_setting("scheduleAction", json!(id)); }
                    }
                });
                if act == "dim" {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        ui.label(RichText::new("BRIGHTNESS").font(bold(10.5)).color(TEXT3));
                        let mut b = s["scheduleBrightness"].as_f64().unwrap_or(20.0);
                        let r = slider(ui, &mut b, 0.0, 100.0, 5.0, 360.0, accent());
                        ui.label(RichText::new(format!("{}%", b.round())).font(font(12.5)).color(TEXT2));
                        if r.changed() { app.st["settings"]["scheduleBrightness"] = json!(b); }
                        if r.drag_stopped() || (r.changed() && !r.dragged()) { app.call("settings:set", json!({ "scheduleBrightness": b })); }
                    });
                }
                if act == "profile" {
                    let names = profile_names(app);
                    let mut cur = s["scheduleProfile"].as_str().unwrap_or("").to_string();
                    if (cur.is_empty() || !names.contains(&cur)) && !names.is_empty() && cur.is_empty() { cur = names[0].clone(); app.set_setting("scheduleProfile", json!(cur)); }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        ui.label(RichText::new("PROFILE").font(bold(10.5)).color(TEXT3));
                        let opts: Vec<(String, String)> = names.iter().map(|n| (n.clone(), n.clone())).collect();
                        if let Some(v) = select(ui, "scProf", &cur, &opts, 220.0) { app.set_setting("scheduleProfile", json!(v)); }
                        let (r, _) = ui.allocate_exact_size(vec2(220.0, 30.0), Sense::hover());
                        profile_strip(app, ui, &format!("sched:{cur}"), &cur, r, 0.35);
                        rounded_mask(ui.painter(), r, 8.0, PANEL);
                    });
                }
            });
            status(app, ui, &s, on, &act, &from, &to, &days);
        });
        egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(12).inner_margin(egui::Margin::symmetric(18, 16)).show(ui, |ui| {
            ui.set_width(w - 36.0);
            let mut away = s["offWhenAway"].as_bool().unwrap_or(false);
            head(ui, icon::LOCK, away, "When you're away", "Turn the lights off while the PC is locked, the display is off or the PC sleeps, and back on when you return. Your on/off setting isn't changed.", |ui| {
                if switch(ui, &mut away, false) { app.set_setting("offWhenAway", json!(away)); }
            });
        });
    });
}

fn timeline(ui: &mut Ui, f: i64, t: i64, act: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    let line = Rect::from_min_size(r.min + vec2(0.0, 14.0), vec2(r.width(), 46.0 - 14.0 + 14.0));
    let line = Rect::from_min_max(line.min, pos2(line.right(), line.top() + 32.0));
    let p = ui.painter();
    p.rect(line, 10, INPUT, Stroke::new(1.0, LINE2), StrokeKind::Inside);
    for h in 1..24 { let x = line.left() + line.width() * h as f32 / 24.0; p.line_segment([pos2(x, line.top() + 1.0), pos2(x, line.bottom() - 1.0)], Stroke::new(1.0, Color32::from_rgb(0x15, 0x19, 0x27))); }
    let parts: Vec<(i64, i64)> = if f == t { vec![] } else if f < t { vec![(f, t)] } else { vec![(f, 1440), (0, t)] };
    for (a, b) in parts {
        let x0 = line.left() + line.width() * a as f32 / 1440.0;
        let x1 = line.left() + line.width() * b as f32 / 1440.0;
        let sr = Rect::from_min_max(pos2(x0, line.top() + 4.0), pos2(x1, line.bottom() - 4.0));
        match act {
            "off" => { p.rect(sr, 7, Color32::from_rgb(0x2b, 0x2f, 0x45), Stroke::new(1.0, Color32::from_rgb(0x3a, 0x41, 0x60)), StrokeKind::Inside); }
            "profile" => { swatch_grad(p, sr, &RAINBOW, 7.0, INPUT); }
            _ => {
                p.rect_filled(sr.expand(3.0), 9, accent_a(0.18));
                gradient_rect(p, sr, egui::CornerRadius::same(7), if act == "dim" { Color32::from_rgb(0x5b, 0x3d, 0xf5) } else { accent() }, if act == "dim" { accent() } else { Color32::from_rgb(0xb1, 0x4d, 0xff) }, false);
            }
        }
    }
    for h in [0, 3, 6, 9, 12, 15, 18, 21] {
        let x = line.left() + line.width() * h as f32 / 24.0;
        p.text(pos2(if h == 0 { x } else { x }, line.bottom() + 4.0), if h == 0 { Align2::LEFT_TOP } else { Align2::CENTER_TOP }, format!("{h:02}:00"), font(10.5), TEXT3);
    }
    let (nm, _) = now_local();
    let x = line.left() + line.width() * nm as f32 / 1440.0;
    p.rect_filled(Rect::from_min_max(pos2(x - 1.0, line.top() - 6.0), pos2(x + 1.0, line.bottom() + 6.0)), 1, Color32::WHITE);
    badge_rect(p, pos2(x, line.top() - 6.0), Align2::CENTER_BOTTOM, &format!("Now {}", fmt_t(nm)), BG, Color32::WHITE, 9.5);
}

#[allow(clippy::too_many_arguments)]
fn status(app: &App, ui: &mut Ui, s: &Value, on: bool, act: &str, from: &str, to: &str, days: &[i64]) {
    ui.horizontal(|ui| {
        let live = on && app.auto["schedule"].as_bool().unwrap_or(false) || on && app.auto["schedule"].is_object();
        status_dot(ui, live);
        let what = match act { "off" => "lights off".to_string(), "profile" => format!("using {}", s["scheduleProfile"].as_str().unwrap_or("")), _ => format!("lights dimmed to {}%", s["scheduleBrightness"].as_f64().unwrap_or(20.0).round()) };
        let text = if !on { "The schedule is off".to_string() } else if live { format!("Active now: {what} until {to}") } else {
            let f = hm(from);
            let (nm, wd) = now_local();
            let mut wait = None;
            for k in 0..8 { let day = (wd + k) % 7; let m = k * 1440 + f - nm; if m > 0 && (days.is_empty() || days.contains(&day)) { wait = Some(m); break; } }
            match wait { None => "No days chosen".to_string(), Some(m) => format!("Starts at {from} (in {}): {what}", fmt_dur(m)) }
        };
        ui.label(RichText::new(text).font(font(12.0)).color(if live { OK } else { TEXT3 }));
    });
}
