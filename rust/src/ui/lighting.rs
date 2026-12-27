//! Lighting page: live device preview, the "Apply to" target list, the effect gallery and the effect settings.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use serde_json::{json, Value};

use super::theme::*;
use super::{App, Page};
use crate::effects;

pub const PRESETS: [&str; 14] = ["#ff0000", "#ff5a00", "#ffb000", "#ffee00", "#7dff00", "#00ff50", "#00ffd0", "#00b4ff", "#0040ff", "#6a00ff", "#c000ff", "#ff00c8", "#ff0060", "#ffffff"];

pub fn zone_key(d: &Value, z: &Value) -> String { format!("{}::{}", d["key"].as_str().unwrap_or(""), z["name"].as_str().unwrap_or("")) }

/// A device's settings in the active profile, with defaults filled in.
pub fn dev_cfg(app: &App, d: &Value) -> Value {
    let mut o = json!({ "mode": if d["perLed"].as_bool().unwrap_or(false) { "software" } else { "hardware" }, "brightness": 100, "balance": [100, 100, 100], "reverse": false, "hw": null });
    if let Some(p) = app.prof()["devices"].get(d["key"].as_str().unwrap_or("")).and_then(|v| v.as_object()) {
        for (k, v) in p { o[k] = v.clone(); }
    }
    o
}

pub struct Target { pub global: bool, pub source: String, pub effect: String, pub params: Value }

pub fn target_info(app: &mut App) -> Target {
    let p = app.prof().clone();
    if app.target == "global" {
        return Target { global: true, source: "custom".into(), effect: p["global"]["effect"].as_str().unwrap_or("").into(), params: p["global"]["params"].clone() };
    }
    let zc = p["zones"].get(&app.target).cloned();
    if zc.is_none() {
        let exists = app.devices().iter().any(|d| d["zones"].as_array().map(|zs| zs.iter().any(|z| zone_key(d, z) == app.target)).unwrap_or(false));
        if !exists { app.target = "global".into(); return target_info(app); }
    }
    let z = zc.unwrap_or(json!({ "source": "sync" }));
    Target {
        global: false,
        source: z["source"].as_str().unwrap_or("sync").into(),
        effect: z["effect"].as_str().map(String::from).unwrap_or_else(|| p["global"]["effect"].as_str().unwrap_or("").into()),
        params: if z["params"].is_object() { z["params"].clone() } else { p["global"]["params"].clone() },
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let full = ui.available_rect_before_wrap();
    let stage = Rect::from_min_size(full.min, vec2(full.width(), 168.0));
    let grid = Rect::from_min_max(pos2(full.left(), stage.bottom() + 14.0), full.max);
    draw_stage(app, ui, stage);
    let left = Rect::from_min_size(grid.min, vec2(270.0, grid.height()));
    let right = Rect::from_min_max(pos2(grid.right() - 330.0, grid.top()), grid.max);
    let mid = Rect::from_min_max(pos2(left.right() + 14.0, grid.top()), pos2(right.left() - 14.0, grid.bottom()));
    targets_panel(app, ui, left);
    gallery_panel(app, ui, mid);
    params_panel(app, ui, right);
    ui.allocate_rect(full, Sense::hover());
}

/// Panel frame with a 46 px head; returns (head, body) rects.
pub fn panel_rects(ui: &Ui, rect: Rect) -> (Rect, Rect) {
    let p = ui.painter();
    p.rect(rect, 12, PANEL, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let head = Rect::from_min_size(rect.min, vec2(rect.width(), 46.0));
    p.line_segment([pos2(rect.left() + 1.0, head.bottom()), pos2(rect.right() - 1.0, head.bottom())], Stroke::new(1.0, LINE));
    (head.shrink2(vec2(14.0, 0.0)), Rect::from_min_max(pos2(rect.left() + 1.0, head.bottom() + 1.0), rect.max - vec2(1.0, 1.0)))
}
fn child(ui: &mut Ui, rect: Rect, layout: egui::Layout) -> Ui { ui.new_child(UiBuilder::new().max_rect(rect).layout(layout)) }

// ------------------------------------------------------------------ stage
fn draw_stage(app: &mut App, ui: &mut Ui, rect: Rect) {
    let st = app.st["status"].clone();
    let devs = app.devices();
    let connected = st["connected"].as_bool().unwrap_or(false);
    if !connected || devs.is_empty() {
        card_bg(ui.painter(), rect, BG);
        let mut c = child(ui, rect, egui::Layout::top_down(egui::Align::Center));
        c.add_space(rect.height() / 2.0 - 40.0);
        if !connected {
            c.label(RichText::new(if st["connecting"].as_bool().unwrap_or(true) { "Scanning your hardware…" } else { "Hardware not available" }).font(semi(15.0)).color(TEXT));
            text2(&mut c, st["error"].as_str().filter(|e| !e.is_empty()).unwrap_or("Looking for RGB controllers on USB, the motherboard, memory and graphics cards."));
            c.add_space(6.0);
            if button(&mut c, "Scan again", Btn::Ghost, false).clicked() { app.call("devices:rescan", Value::Null); }
        } else {
            c.add_space(16.0);
            text2(&mut c, "No supported RGB devices were found.");
        }
        return;
    }
    let mut c = child(ui, rect, egui::Layout::top_down(egui::Align::Min));
    let n = devs.len() as f32;
    let avail = rect.width();
    let gap = 12.0;
    let w = ((avail - gap * (n - 1.0)) / n).clamp(220.0, 420.0);
    let power = app.sbool("power");
    let frame = app.frame.clone();
    egui::ScrollArea::horizontal().id_salt("stage").auto_shrink([false, true]).show(&mut c, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for d in &devs {
                let (r, resp) = ui.allocate_exact_size(vec2(w, rect.height() - 8.0), Sense::click());
                let cfg = dev_cfg(app, d);
                let mode = cfg["mode"].as_str().unwrap_or("software").to_string();
                let p = ui.painter();
                card_bg(p, r, BG);
                p.rect_stroke(r, 12, Stroke::new(1.0, if resp.hovered() { LINE2 } else { LINE }), StrokeKind::Inside);
                let inner = r.shrink2(vec2(14.0, 12.0));
                p.text(inner.left_top(), Align2::LEFT_TOP, format!("{} · {}", d["type"].as_str().unwrap_or(""), d["vendor"].as_str().unwrap_or("")).to_uppercase(), bold(9.5), TEXT3);
                let badge = match mode.as_str() {
                    "software" => ("Effects".to_string(), Color32::from_rgb(0xc3, 0xb5, 0xff), accent_a(0.18)),
                    "hardware" => {
                        let m = cfg["hw"]["mode"].as_str().map(String::from).or_else(|| d["modes"].as_array().and_then(|ms| ms.iter().find(|m| !m["name"].as_str().unwrap_or("").eq_ignore_ascii_case("direct")).and_then(|m| m["name"].as_str().map(String::from)))).unwrap_or_default();
                        (format!("HW · {m}"), TEXT2, PANEL2)
                    }
                    _ => ("Not controlled".to_string(), TEXT2, PANEL2),
                };
                let br = badge_rect(p, inner.right_top(), Align2::RIGHT_TOP, &badge.0, badge.1, badge.2, 9.5);
                let name = d["name"].as_str().unwrap_or("");
                let g = p.layout(name.to_string(), semi(13.0), TEXT, inner.width() - br.width() - 8.0);
                let name_rect_y = inner.top() + 15.0;
                p.galley_with_override_text_color(pos2(inner.left(), name_rect_y), truncate(p, name, semi(13.0), inner.width() - br.width() - 8.0), TEXT);
                let _ = g;
                // LED rows
                let canvas = Rect::from_min_max(pos2(inner.left(), name_rect_y + 22.0), inner.max);
                let zones: Vec<&Value> = d["zones"].as_array().map(|z| z.iter().filter(|z| z["count"].as_u64().unwrap_or(0) > 0).collect()).unwrap_or_default();
                let live = mode == "software" && power;
                let buf = frame.get(d["index"].to_string()).and_then(|v| v.as_array());
                let row_h = canvas.height() / zones.len().max(1) as f32;
                let (mut gr, mut gg, mut gb, mut gn) = (0f32, 0f32, 0f32, 0f32);
                for (zi, z) in zones.iter().enumerate() {
                    let y0 = canvas.top() + zi as f32 * row_h;
                    let n = z["count"].as_u64().unwrap_or(0) as usize;
                    p.text(pos2(canvas.left(), y0 + 2.0), Align2::LEFT_TOP, format!("{} · {}", z["name"].as_str().unwrap_or(""), n), font(10.0), Color32::from_rgb(0x5d, 0x64, 0x7d));
                    let availw = canvas.width() - 4.0;
                    let size = (availw / n as f32 - 3.0).clamp(3.0, 16.0).min((row_h - 24.0).max(3.0));
                    let gapx = if n > 1 { (size * 0.9 + 3.0).min((availw - size) / (n - 1) as f32) } else { 0.0 };
                    let total = size + gapx * (n.saturating_sub(1)) as f32;
                    let x0 = canvas.left() + (canvas.width() - total) / 2.0;
                    let cy = y0 + 16.0 + (row_h - 16.0) / 2.0;
                    let start = z["start"].as_u64().unwrap_or(0) as usize;
                    for i in 0..n {
                        let (mut rr, mut g2, mut bb) = (30u8, 33u8, 45u8);
                        if live {
                            if let Some(b) = buf {
                                let o = (start + i) * 3;
                                if o + 2 < b.len() {
                                    rr = b.get(o).and_then(|v| v.as_u64()).unwrap_or(0) as u8; g2 = b.get(o + 1).and_then(|v| v.as_u64()).unwrap_or(0) as u8; bb = b.get(o + 2).and_then(|v| v.as_u64()).unwrap_or(0) as u8;
                                    gr += rr as f32; gg += g2 as f32; gb += bb as f32; gn += 1.0;
                                }
                            }
                        }
                        let lit = rr as u32 + g2 as u32 + bb as u32 > 30;
                        let cx = x0 + i as f32 * gapx + size / 2.0;
                        let col = Color32::from_rgb(rr.max(22), g2.max(24), bb.max(34));
                        if lit { p.circle_filled(pos2(cx, cy), size * 0.5 + 4.0, Color32::from_rgba_unmultiplied(rr, g2, bb, 14)); p.circle_filled(pos2(cx, cy), size * 0.5 + 2.0, Color32::from_rgba_unmultiplied(rr, g2, bb, 30)); }
                        if size >= 9.0 { p.rect_filled(Rect::from_center_size(pos2(cx, cy), vec2(size, size)), 3, col); } else { p.circle_filled(pos2(cx, cy), size / 2.0, col); }
                    }
                }
                if gn > 0.0 {
                    let avg = Color32::from_rgb((gr / gn) as u8, (gg / gn) as u8, (gb / gn) as u8);
                    let gl = Rect::from_min_max(pos2(r.left() + 2.0, r.bottom() - r.height() * 0.6), r.max - vec2(2.0, 2.0));
                    super::gradient_v(p, gl, Color32::TRANSPARENT, alpha(avg, 0.2));
                    rounded_mask(p, r.shrink(0.5), 12.0, BG);
                    p.rect_stroke(r, 12, Stroke::new(1.0, if resp.hovered() { LINE2 } else { LINE }), StrokeKind::Inside);
                }
                if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
                if resp.clicked() {
                    if mode != "software" { app.go(Page::Devices); }
                    else if let Some(z) = d["zones"].as_array().and_then(|zs| zs.iter().find(|z| z["count"].as_u64().unwrap_or(0) > 0)) { app.target = zone_key(d, z); }
                }
            }
        });
    });
}

/// The dark radial-looking card background of the stage (`.dev-card`).
fn card_bg(p: &egui::Painter, r: Rect, bg: Color32) {
    super::gradient_v(p, r, Color32::from_rgb(0x16, 0x1a, 0x29), Color32::from_rgb(0x0f, 0x11, 0x1a));
    rounded_mask(p, r, 12.0, bg);
    p.rect_stroke(r, 12, Stroke::new(1.0, LINE), StrokeKind::Inside);
}

pub fn truncate(p: &egui::Painter, text: &str, f: egui::FontId, max: f32) -> std::sync::Arc<egui::Galley> {
    let g = p.layout_no_wrap(text.to_string(), f.clone(), TEXT);
    if g.size().x <= max || text.is_empty() { return g; }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        if p.layout_no_wrap(s, f.clone(), TEXT).size().x <= max { lo = mid; } else { hi = mid - 1; }
    }
    p.layout_no_wrap(chars[..lo].iter().collect::<String>() + "…", f, TEXT)
}

// ------------------------------------------------------------------ targets
fn effect_colors(eff: &Value) -> Vec<Color32> {
    let p = &eff["params"];
    if let Some(a) = p["colors"].as_array() { a.iter().filter_map(|c| c.as_str().and_then(hex)).collect() }
    else if let Some(c) = p["color"].as_str().and_then(hex) { vec![c, c] } else { vec![] }
}

fn targets_panel(app: &mut App, ui: &mut Ui, rect: Rect) {
    let (head, body) = panel_rects(ui, rect);
    let mut h = child(ui, head, egui::Layout::left_to_right(egui::Align::Center));
    h3(&mut h, "Apply to");
    h.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new("Span devices").font(font(12.0)).color(TEXT2));
        let mut span = app.prof()["span"].as_bool().unwrap_or(false);
        let r = switch(ui, &mut span, true);
        if r { app.st["profile"]["span"] = json!(span); app.call("profile:set", json!({ "span": span })); }
    }).response.on_hover_text("One continuous effect flowing across all synced devices");
    let mut b = child(ui, body.shrink(1.0), egui::Layout::top_down(egui::Align::Min));
    let prof = app.prof().clone();
    let devs = app.devices();
    egui::ScrollArea::vertical().id_salt("targets").auto_shrink([false, false]).show(&mut b, |ui| {
        egui::Frame::NONE.inner_margin(8).show(ui, |ui| {
            // One fixed width for every row, so a long device name can never push the badges out.
            let w = ui.available_width();
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 4.0;
            let g = &prof["global"];
            let sub = format!("{}{}", app.effect_name(g["effect"].as_str().unwrap_or("")), if prof["span"].as_bool().unwrap_or(false) { " · spanning" } else { "" });
            if target_row(ui, w, app.target == "global", false, Swatch::Rainbow, "All synced zones", &sub, None).clicked() { app.target = "global".into(); }
            for d in &devs {
                let cfg = dev_cfg(app, d);
                let mode = cfg["mode"].as_str().unwrap_or("");
                let ctl = mode == "software";
                ui.add_space(6.0);
                {
                    let (hr, _) = ui.allocate_exact_size(vec2(w, 16.0), Sense::hover());
                    let p = ui.painter();
                    let state = if ctl { "" } else if mode == "hardware" { "HW MODE" } else { "OFF" };
                    let mut sw = if state.is_empty() { 0.0 } else { p.text(pos2(hr.right() - 4.0, hr.center().y), Align2::RIGHT_CENTER, state, bold(9.5), TEXT3).width() + 8.0 };
                    let b = &app.st["battery"][d["key"].as_str().unwrap_or("")];
                    if let Some(pct) = b["percent"].as_u64() { sw += paint_battery(p, hr.right() - 4.0 - sw, hr.center().y, pct, b["charging"] == json!(true), 9.5) + 8.0; }
                    let name = d["name"].as_str().unwrap_or("").to_uppercase();
                    let g = truncate(p, &name, bold(9.5), hr.width() - 8.0 - sw);
                    p.galley_with_override_text_color(pos2(hr.left() + 4.0, hr.center().y - g.size().y / 2.0), g, TEXT3);
                }
                for z in d["zones"].as_array().cloned().unwrap_or_default() {
                    let zk = zone_key(d, &z);
                    let zc = prof["zones"].get(&zk).cloned().unwrap_or(json!({ "source": "sync" }));
                    let src = zc["source"].as_str().unwrap_or("sync").to_string();
                    let count = z["count"].as_u64().unwrap_or(0);
                    let sub = if count == 0 { "No LEDs configured".to_string() } else {
                        format!("{count} LED{}{}", if count > 1 { "s" } else { "" }, if src == "custom" { format!(" · {}", app.effect_name(zc["effect"].as_str().unwrap_or(""))) } else { String::new() })
                    };
                    let sw = if src == "off" { Swatch::Off } else { Swatch::Cols(effect_colors(if src == "custom" { &zc } else { &prof["global"] })) };
                    let disabled = !ctl || count == 0;
                    let badge = if ctl && count > 0 { Some(src.as_str()) } else { None };
                    if target_row(ui, w, app.target == zk, disabled, sw, z["name"].as_str().unwrap_or(""), &sub, badge).clicked() {
                        if disabled { app.go(Page::Devices); } else { app.target = zk; }
                    }
                }
            }
        });
    });
}

enum Swatch { Rainbow, Off, Cols(Vec<Color32>) }

fn target_row(ui: &mut Ui, w: f32, sel: bool, disabled: bool, sw: Swatch, title: &str, sub: &str, badge: Option<&str>) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
    let p = ui.painter();
    let fade = if disabled { 0.5 } else { 1.0 };
    if sel { p.rect(r, 9, accent_a(0.14), Stroke::new(1.0, accent_a(0.45)), StrokeKind::Inside); }
    else if resp.hovered() { p.rect_filled(r, 9, Color32::from_rgb(0x18, 0x1c, 0x2b)); }
    let bg = if sel { mix(PANEL, accent(), 0.14) } else if resp.hovered() { Color32::from_rgb(0x18, 0x1c, 0x2b) } else { PANEL };
    let s = Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 13.0), vec2(26.0, 26.0));
    match sw {
        Swatch::Rainbow => { let mut c = RAINBOW.to_vec(); c.push(RAINBOW[0]); swatch_grad(p, s, &c, 7.0, bg); }
        Swatch::Off => { p.rect_filled(s, 7, Color32::from_rgb(0x1a, 0x1d, 0x29)); }
        Swatch::Cols(c) if !c.is_empty() => swatch_grad(p, s, &c, 7.0, bg),
        Swatch::Cols(_) => { swatch_grad(p, s, &RAINBOW, 7.0, bg); }
    }
    p.rect_stroke(s, 7, Stroke::new(1.0, Color32::from_white_alpha(20)), StrokeKind::Inside);
    let tx = s.right() + 10.0;
    let badge_w = badge.map(|_| 62.0).unwrap_or(0.0);
    let g = truncate(p, title, semi(13.0), r.right() - tx - badge_w - 6.0);
    p.galley_with_override_text_color(pos2(tx, r.top() + 6.0), g, alpha(TEXT, fade));
    p.text(pos2(tx, r.top() + 25.0), Align2::LEFT_TOP, sub, font(11.0), alpha(TEXT3, fade));
    if let Some(b) = badge {
        let (fg, bgc) = match b { "sync" => (Color32::from_rgb(0x6f, 0xe3, 0xff), alpha(ACCENT2, 0.12)), "custom" => (mix(accent(), Color32::WHITE, 0.45), accent_a(0.16)), _ => (TEXT3, Color32::from_rgb(0x1f, 0x23, 0x33)) };
        badge_rect(p, pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, &b.to_uppercase(), fg, bgc, 9.5);
    }
    if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
    resp
}

// ------------------------------------------------------------------ gallery
fn gallery_panel(app: &mut App, ui: &mut Ui, rect: Rect) {
    let (head, body) = panel_rects(ui, rect);
    let mut h = child(ui, head, egui::Layout::left_to_right(egui::Align::Center));
    h3(&mut h, "Effects");
    let mut cats: Vec<&str> = vec!["All"];
    for d in &app.defs { if !cats.contains(&d.category) { cats.push(d.category); } }
    let cats: Vec<String> = cats.iter().map(|s| s.to_string()).collect();
    h.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for c in cats.iter().rev() {
            let on = *c == app.cat;
            let f = semi(12.0);
            let w = ui.fonts_mut(|fo| fo.layout_no_wrap(c.clone(), f.clone(), TEXT).size().x) + 20.0;
            let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
            let p = ui.painter();
            if on { p.rect(r, 7, PANEL2, Stroke::new(1.0, LINE2), StrokeKind::Inside); }
            p.text(r.center(), Align2::CENTER_CENTER, c, f, if on || resp.hovered() { TEXT } else { TEXT2 });
            if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
            if resp.clicked() { app.cat = c.clone(); }
        }
    });
    let ti = target_info(app);
    let list: Vec<(String, String, String, Option<String>)> = app.defs.iter().filter(|d| app.cat == "All" || d.category == app.cat).map(|d| (d.id.to_string(), d.name.to_string(), d.icon.to_string(), d.needs.map(String::from))).collect();
    let mut b = child(ui, body.shrink(1.0), egui::Layout::top_down(egui::Align::Min));
    let mut chosen = None;
    egui::ScrollArea::vertical().id_salt("gallery").auto_shrink([false, false]).show(&mut b, |ui| {
        egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
            let avail = ui.available_width();
            let cols = ((avail + 10.0) / 160.0).floor().max(1.0) as usize;
            let w = (avail - 10.0 * (cols - 1) as f32) / cols as f32;
            for row in list.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (id, name, ic, needs) in row {
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 84.0), Sense::click());
                        let sel = ti.source == "custom" && ti.effect == *id;
                        let params = if sel { ti.params.clone() } else { effects::defaults(id) };
                        let cols_ = app.preview(&format!("fx:{id}"), id, &params, 36);
                        let lift = if resp.hovered() { -1.0 } else { 0.0 };
                        let r = r.translate(vec2(0.0, lift));
                        let p = ui.painter();
                        p.rect_filled(r, 10, DEEP);
                        let strip = Rect::from_min_size(r.min, vec2(r.width(), 46.0));
                        led_strip(p, strip, &cols_, 1.0);
                        rounded_mask(p, r, 10.0, PANEL);
                        p.rect_stroke(r, 10, Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { accent() } else if resp.hovered() { LINE2 } else { LINE }), StrokeKind::Inside);
                        if let Some(n) = needs {
                            let t = match n.as_str() { "audio" => "♪ AUDIO", "screen" => "SCREEN", _ => "CPU" };
                            badge_rect(p, pos2(r.right() - 6.0, r.top() + 6.0), Align2::RIGHT_TOP, t, Color32::from_rgb(0xff, 0xd0, 0x8a), Color32::from_black_alpha(140), 8.5);
                        }
                        let ly = strip.bottom() + 19.0;
                        p.text(pos2(r.left() + 10.0, ly), Align2::LEFT_CENTER, ic, font(13.0), TEXT);
                        let g = truncate(p, name, semi(12.5), r.width() - 40.0);
                        p.galley_with_override_text_color(pos2(r.left() + 30.0, ly - g.size().y / 2.0), g, TEXT);
                        if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
                        if resp.clicked() { chosen = Some(id.clone()); }
                    }
                });
                ui.add_space(4.0);
            }
        });
    });
    if let Some(id) = chosen { choose_effect(app, &id); }
}

/// Keeps compatible settings (colors, speed…) when switching effects.
fn carry_params(app: &App, from: &str, from_params: &Value, to: &str) -> Value {
    let mut out = effects::defaults(to);
    let (Some(f), Some(t)) = (app.def(from), app.def(to)) else { return out };
    for tp in &t.params {
        let k = tp["key"].as_str().unwrap_or("");
        let same = f.params.iter().any(|fp| fp["key"] == tp["key"] && fp["type"] == tp["type"]);
        if same && ["colors", "speed", "reverse", "sensitivity"].contains(&k) && !from_params[k].is_null() { out[k] = from_params[k].clone(); }
    }
    out
}

/// Each effect's settings are remembered per profile (and per zone), so going back to an effect restores them.
fn choose_effect(app: &mut App, id: &str) {
    let ti = target_info(app);
    if ti.source == "custom" && ti.effect == id { return; }
    let holder = if ti.global { app.prof()["global"].clone() } else { app.prof()["zones"].get(&app.target).cloned().unwrap_or(json!({})) };
    let mut saved = holder["saved"].as_object().cloned().unwrap_or_default();
    if ti.source == "custom" && !ti.effect.is_empty() && ti.params.is_object() { saved.insert(ti.effect.clone(), ti.params.clone()); }
    let params = saved.get(id).cloned().unwrap_or_else(|| carry_params(app, &ti.effect, &ti.params, id));
    if ti.global {
        let g = json!({ "effect": id, "params": params, "saved": saved });
        app.st["profile"]["global"] = g.clone();
        app.call("profile:setGlobal", g);
    } else {
        let z = json!({ "source": "custom", "effect": id, "params": params, "saved": saved });
        let k = app.target.clone();
        if !app.st["profile"]["zones"].is_object() { app.st["profile"]["zones"] = json!({}); }
        app.st["profile"]["zones"][&k] = z.clone();
        app.call("zone:set", json!({ "key": k, "patch": z }));
    }
}

// ------------------------------------------------------------------ params
fn commit_params(app: &mut App) {
    if app.target == "global" { let g = app.prof()["global"].clone(); app.call("profile:setGlobal", g); }
    else { let k = app.target.clone(); let z = app.prof()["zones"][&k].clone(); app.call("zone:set", json!({ "key": k, "patch": z })); }
}

fn set_param(app: &mut App, key: &str, v: Value) {
    if app.target == "global" {
        app.st["profile"]["global"]["params"][key] = v;
    } else {
        let k = app.target.clone();
        if !app.st["profile"]["zones"].is_object() { app.st["profile"]["zones"] = json!({}); }
        if !app.st["profile"]["zones"][&k].is_object() {
            let g = app.prof()["global"].clone();
            app.st["profile"]["zones"][&k] = json!({ "source": "custom", "effect": g["effect"], "params": g["params"] });
        }
        app.st["profile"]["zones"][&k]["params"][key] = v;
    }
    commit_params(app);
}

fn set_zone_source(app: &mut App, src: &str) {
    let k = app.target.clone();
    let g = app.prof()["global"].clone();
    let mut zc = app.prof()["zones"].get(&k).cloned().filter(|v| v.is_object()).unwrap_or(json!({}));
    if src == "custom" && zc["effect"].is_null() { zc["effect"] = g["effect"].clone(); zc["params"] = g["params"].clone(); }
    zc["source"] = json!(src);
    if !app.st["profile"]["zones"].is_object() { app.st["profile"]["zones"] = json!({}); }
    app.st["profile"]["zones"][&k] = zc.clone();
    app.call("zone:set", json!({ "key": k, "patch": zc }));
}

fn reset_params(app: &mut App) {
    let ti = target_info(app);
    if ti.source != "custom" { return; }
    let params = effects::defaults(&ti.effect);
    if ti.global { app.st["profile"]["global"]["params"] = params; }
    else { let k = app.target.clone(); app.st["profile"]["zones"][&k]["params"] = params; }
    app.sel_color.clear();
    commit_params(app);
}

fn params_panel(app: &mut App, ui: &mut Ui, rect: Rect) {
    let (head, body) = panel_rects(ui, rect);
    let ti = target_info(app);
    let mut h = child(ui, head, egui::Layout::left_to_right(egui::Align::Center));
    h3(&mut h, if ti.global { "Sync effect" } else { app.target.split("::").nth(1).unwrap_or("") });
    let mut reset = false;
    h.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { if button(ui, "Reset", Btn::Ghost, true).clicked() { reset = true; } });
    if reset { reset_params(app); }
    let mut b = child(ui, body.shrink(1.0), egui::Layout::top_down(egui::Align::Min));
    let ti = target_info(app);
    egui::ScrollArea::vertical().id_salt("params").auto_shrink([false, false]).show(&mut b, |ui| {
        egui::Frame::NONE.inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 16.0;
            if !ti.global {
                let opts = [("sync".to_string(), "Follow sync"), ("custom".to_string(), "Own effect"), ("off".to_string(), "Off")];
                if let Some(s) = seg(ui, &ti.source, &opts, true) { set_zone_source(app, &s); return; }
                if ti.source != "custom" {
                    let gname = app.effect_name(app.prof()["global"]["effect"].as_str().unwrap_or(""));
                    text2(ui, &if ti.source == "sync" { format!("This zone follows the synced effect ({gname}). Pick an effect in the gallery to give it its own.") } else { "This zone is turned off.".to_string() });
                    return;
                }
            }
            let Some(def) = app.def(&ti.effect).map(|d| (d.name, d.category, d.icon, d.needs, d.params.clone())) else { return };
            let (name, category, ic, needs, params) = def;
            if needs == Some("audio") { note(ui, |ui| audio_picker(app, ui)); }
            if needs == Some("screen") { note(ui, |ui| { ui.label(RichText::new("Samples your primary monitor at low resolution, about 15 times a second.").font(font(12.0)).color(Color32::from_rgb(0xff, 0xd0, 0x8a))); }); }
            ui.horizontal(|ui| {
                ui.label(RichText::new(ic).font(font(22.0)));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(name).font(semi(15.0)).color(TEXT));
                    ui.label(RichText::new(category).font(font(11.5)).color(TEXT3));
                });
            });
            for pd in params {
                let key = pd["key"].as_str().unwrap_or("").to_string();
                let val = if ti.params[&key].is_null() { pd["default"].clone() } else { ti.params[&key].clone() };
                if let Some(nv) = param_widget(app, ui, &pd, &val) { set_param(app, &key, nv); }
            }
        });
    });
}

/// The amber note box above the parameters (`.note`).
fn note(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(alpha(WARN, 0.08)).stroke(Stroke::new(1.0, alpha(WARN, 0.25))).corner_radius(8).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

fn label_row(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(semi(12.0)).color(TEXT2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(RichText::new(value).font(font(12.0)).color(TEXT)); });
    });
}

fn param_widget(app: &mut App, ui: &mut Ui, pd: &Value, val: &Value) -> Option<Value> {
    let key = pd["key"].as_str().unwrap_or("");
    let label = pd["label"].as_str().unwrap_or("");
    let mut out = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 7.0;
        match pd["type"].as_str().unwrap_or("") {
            "range" => {
                let (min, max) = (pd["min"].as_f64().unwrap_or(0.0), pd["max"].as_f64().unwrap_or(100.0));
                let mut v = val.as_f64().unwrap_or(min);
                label_row(ui, label, &format!("{}{}", v.round(), pd["unit"].as_str().unwrap_or("")));
                if slider(ui, &mut v, min, max, pd["step"].as_f64().unwrap_or(1.0), ui.available_width(), accent()).changed() { out = Some(json!(v.round())); }
            }
            "toggle" => {
                let mut on = val.as_bool().unwrap_or(false);
                if switch_label(ui, &mut on, label) { out = Some(json!(on)); }
            }
            "select" => {
                ui.label(RichText::new(label).font(semi(12.0)).color(TEXT2));
                let opts: Vec<(String, String)> = pd["options"].as_array().map(|a| a.iter().map(|o| (o[0].as_str().unwrap_or("").to_string(), o[1].as_str().unwrap_or("").to_string())).collect()).unwrap_or_default();
                if let Some(v) = select(ui, ("p", key), &val.as_str().unwrap_or("").to_string(), &opts, ui.available_width() - 8.0) { out = Some(json!(v)); }
            }
            "color" => {
                ui.label(RichText::new(label).font(semi(12.0)).color(TEXT2));
                let c = val.as_str().and_then(hex).unwrap_or(Color32::WHITE);
                if let Some(nc) = color_field(app, ui, &format!("c:{key}"), c, true) { out = Some(json!(to_hex(nc))); }
                if let Some(pc) = presets(ui) { out = Some(json!(pc)); }
            }
            "colors" => {
                let mut cols: Vec<String> = val.as_array().map(|a| a.iter().filter_map(|c| c.as_str().map(String::from)).collect()).unwrap_or_default();
                if cols.is_empty() { cols = pd["default"].as_array().map(|a| a.iter().filter_map(|c| c.as_str().map(String::from)).collect()).unwrap_or_default(); }
                let (mn, mx) = (pd["min"].as_u64().unwrap_or(1) as usize, pd["max"].as_u64().unwrap_or(8) as usize);
                label_row(ui, label, &format!("{}/{}", cols.len(), mx));
                let sk = format!("{}|{key}", app.target);
                let mut sel = app.sel_color.get(&sk).copied().unwrap_or(cols.len().saturating_sub(1)).min(cols.len().saturating_sub(1));
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    let mut remove = None;
                    for i in 0..cols.len() {
                        let c = hex(&cols[i]).unwrap_or(Color32::WHITE);
                        let id = format!("cs:{key}:{i}");
                        let (resp, picked) = color_swatch_picker(app, ui, &id, c, i == sel);
                        if resp.clicked() { sel = i; }
                        if let Some(nc) = picked { cols[i] = to_hex(nc); sel = i; changed = true; }
                        if cols.len() > mn && resp.hovered() || cols.len() > mn && ui.rect_contains_pointer(resp.rect.expand(6.0)) {
                            let xr = Rect::from_center_size(resp.rect.right_top() + vec2(-1.0, 1.0), vec2(16.0, 16.0));
                            let xresp = ui.interact(xr, Id::unique(("x", &id)), Sense::click());
                            let p = ui.painter();
                            p.circle_filled(xr.center(), 8.0, Color32::from_rgb(0x3a, 0x41, 0x60));
                            p.text(xr.center(), Align2::CENTER_CENTER, icon::X, font(11.0), Color32::WHITE);
                            if xresp.clicked() { remove = Some(i); }
                        }
                    }
                    if let Some(i) = remove { cols.remove(i); sel = sel.min(cols.len().saturating_sub(1)); changed = true; }
                    if cols.len() < mx {
                        let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                        let p = ui.painter();
                        p.rect(r, 9, INPUT, Stroke::new(1.0, LINE2), StrokeKind::Inside);
                        p.text(r.center(), Align2::CENTER_CENTER, icon::PLUS, font(15.0), if resp.hovered() { TEXT } else { TEXT2 });
                        if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
                        if resp.on_hover_text("Add color").clicked() {
                            let h = (app.time() * 0.37).fract();
                            cols.push(effects::rgb_to_hex(&effects::hex_to_u8(&json!(to_hex(rgbf(effects::hsv(h, 1.0, 1.0)))))));
                            sel = cols.len() - 1; changed = true;
                        }
                    }
                });
                if let Some(pc) = presets(ui) { if !cols.is_empty() { cols[sel] = pc; changed = true; } }
                app.sel_color.insert(sk, sel);
                if changed { out = Some(json!(cols)); }
            }
            _ => {}
        }
    });
    out
}

/// The row of 14 preset colours; returns the one clicked.
fn presets(ui: &mut Ui) -> Option<String> {
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for c in PRESETS {
            let (r, resp) = ui.allocate_exact_size(vec2(17.0, 17.0), Sense::click());
            ui.painter().rect(r, 5, hex(c).unwrap(), Stroke::new(1.0, Color32::from_white_alpha(if resp.hovered() { 90 } else { 30 })), StrokeKind::Inside);
            if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
            if resp.clicked() { out = Some(c.to_string()); }
        }
    });
    out
}

/// A swatch that opens a colour picker popup. Returns (swatch response, picked colour).
pub fn color_swatch_picker(app: &mut App, ui: &mut Ui, id: &str, c: Color32, selected: bool) -> (egui::Response, Option<Color32>) {
    let resp = swatch(ui, c, 34.0, selected);
    let picked = picker_popup(app, ui, &resp, id, c);
    (resp, picked)
}

/// Swatch plus hex field (`.swatches` of a single colour).
pub fn color_field(app: &mut App, ui: &mut Ui, id: &str, c: Color32, with_hex: bool) -> Option<Color32> {
    let mut out = None;
    ui.horizontal(|ui| {
        let (_, picked) = color_swatch_picker(app, ui, id, c, false);
        if picked.is_some() { out = picked; }
        if with_hex {
            let k = format!("hex:{id}");
            let mut s = app.edits.get(&k).cloned().unwrap_or_else(|| to_hex(c));
            let r = ui.add(egui::TextEdit::singleline(&mut s).desired_width(86.0).font(mono(12.0)).margin(egui::Margin::symmetric(8, 6)));
            if r.changed() { app.edits.insert(k.clone(), s.clone()); }
            if r.lost_focus() {
                if let Some(nc) = hex(&s) { out = Some(nc); }
                app.edits.remove(&k);
            }
        }
    });
    out
}

/// The colour picker popup under a swatch; it stays open while the user drags.
fn picker_popup(app: &mut App, _ui: &mut Ui, resp: &egui::Response, id: &str, c: Color32) -> Option<Color32> {
    let _ = app;
    let mut out = None;
    let _ = id;
    egui::Popup::from_toggle_button_response(resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().slider_width = 220.0;
            let mut col = c;
            if egui::widgets::color_picker::color_picker_color32(ui, &mut col, egui::widgets::color_picker::Alpha::Opaque) && col != c { out = Some(col); }
        });
    out
}

// ------------------------------------------------------------------ audio source
fn audio_picker(app: &mut App, ui: &mut Ui) {
    app.want_audio_devices();
    let d = app.audio_devices.clone().unwrap_or(json!({}));
    let cur = app.settings()["audioDevice"].as_str().unwrap_or("default-output").to_string();
    let mut gain = app.settings()["audioGain"].as_f64().unwrap_or(100.0);
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.label(RichText::new("Listen to").font(font(12.0)).color(TEXT2));
    let def_out = d["outputs"].as_array().and_then(|o| o.iter().find(|x| x["id"] == d["defaultOutput"])).and_then(|x| x["name"].as_str()).map(|n| format!(" ({n})")).unwrap_or_default();
    let mut opts: Vec<(String, String)> = vec![("default-output".into(), format!("Default playback device{def_out}"))];
    for o in d["outputs"].as_array().cloned().unwrap_or_default() { opts.push((format!("out:{}", o["id"].as_str().unwrap_or("")), format!("Playback · {}", o["name"].as_str().unwrap_or("")))); }
    for o in d["inputs"].as_array().cloned().unwrap_or_default() { opts.push((format!("in:{}", o["id"].as_str().unwrap_or("")), format!("Recording · {}", o["name"].as_str().unwrap_or("")))); }
    if let Some(v) = select(ui, "audioDev", &cur, &opts, ui.available_width() - 8.0) { app.set_setting("audioDevice", json!(v)); }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Sensitivity").font(font(12.0)).color(TEXT2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(RichText::new(format!("{}%", gain.round())).font(font(12.0)).color(TEXT2)); });
    });
    let r = slider(ui, &mut gain, 25.0, 400.0, 5.0, ui.available_width(), accent());
    if r.changed() { app.st["settings"]["audioGain"] = json!(gain); }
    if r.drag_stopped() || (r.clicked() && !r.dragged()) || (r.changed() && !r.dragged()) { app.call("settings:set", json!({ "audioGain": gain })); }
    // Level meter.
    let (mr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(mr, 3, PANEL2);
    let lvl = app.audio_level.clamp(0.0, 1.0);
    if lvl > 0.0 {
        let fr = Rect::from_min_size(mr.min, vec2(mr.width() * lvl, mr.height()));
        stops_rect(p, fr, &[Color32::from_rgb(0x22, 0xc5, 0x5e), Color32::from_rgb(0xea, 0xb3, 0x08), Color32::from_rgb(0xef, 0x44, 0x44)][..((lvl * 3.0).ceil() as usize).clamp(1, 3)]);
        rounded_mask(p, mr, 3.0, mix(PANEL, WARN, 0.08));
    }
    let a = &app.st["audio"];
    let msg = a["error"].as_str().filter(|e| !e.is_empty()).map(|e| format!("Could not open this device: {e}")).unwrap_or("Audio is analysed live and never recorded or saved.".into());
    ui.label(RichText::new(msg).font(font(11.5)).color(TEXT3));
}
