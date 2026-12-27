//! Games page: gaming mode, what is driving the lighting right now, and a profile per game or app.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, Rect, RichText, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::profiles::{profile_names, profile_strip};
use super::theme::*;
use super::{App, ConfirmAct, Modal, Tag};

pub fn exe_key(e: &str) -> String {
    let n = e.trim().rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    if n.is_empty() || n.ends_with(".exe") { n } else { format!("{n}.exe") }
}
fn game_name(g: &Value) -> String {
    g["name"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| { let e = g["exe"].as_str().unwrap_or(""); e.strip_suffix(".exe").or(e.strip_suffix(".EXE")).unwrap_or(e).to_string() })
}
fn initials(n: &str) -> String {
    let n = n.trim_end_matches(".exe");
    let s: String = n.split(|c: char| c.is_whitespace() || "._-".contains(c)).filter(|w| !w.is_empty()).take(2).filter_map(|w| w.chars().next()).flat_map(|c| c.to_uppercase()).collect();
    if s.is_empty() { "?".into() } else { s }
}

/// The rounded app icon (`.app-ico`): the exe's own icon when known, otherwise its initials or a glyph.
pub fn app_icon(app: &mut App, ui: &mut Ui, path: &str, name: &str, size: f32, glyph: Option<(&str, Color32)>) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_app_icon(app, ui, r, path, name, glyph);
    r
}
pub fn paint_app_icon(app: &mut App, ui: &Ui, r: Rect, path: &str, name: &str, glyph: Option<(&str, Color32)>) {
    let tex = app.exe_icon(path);
    let p = ui.painter();
    let rad = (r.width() * 0.27) as u8;
    if let Some(t) = tex {
        p.rect(r, rad, Color32::from_rgba_unmultiplied(14, 16, 25, 200), Stroke::new(1.0, LINE2), StrokeKind::Inside);
        let ir = Rect::from_center_size(r.center(), r.size() * 0.78);
        p.image(t.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    } else {
        super::gradient_v(p, r, Color32::from_rgb(0x2a, 0x2f, 0x48), Color32::from_rgb(0x1b, 0x1f, 0x30));
        rounded_mask(p, r, rad as f32, PANEL);
        p.rect_stroke(r, rad, Stroke::new(1.0, LINE2), StrokeKind::Inside);
        match glyph {
            Some((g, c)) => { p.text(r.center(), Align2::CENTER_CENTER, g, font(r.width() * 0.4), c); }
            None => { p.text(r.center(), Align2::CENTER_CENTER, initials(name), bold(r.width() * 0.33), TEXT2); }
        }
    }
}

fn rules(app: &App) -> Vec<Value> { app.settings()["appProfiles"].as_array().cloned().unwrap_or_default() }

pub fn add_game(app: &mut App, a: &Value) {
    let mut rs = rules(app);
    let key = exe_key(a["exe"].as_str().unwrap_or(""));
    if key.is_empty() { return; }
    let name = a["name"].as_str().unwrap_or("").to_string();
    if rs.iter().any(|g| exe_key(g["exe"].as_str().unwrap_or("")) == key) { app.toast(format!("{} is already in the list", if name.is_empty() { &key } else { &name }), false); return; }
    rs.push(json!({ "exe": key, "path": a["path"].as_str().unwrap_or(""), "name": name, "profile": app.st["activeProfile"], "enabled": true }));
    app.set_setting("appProfiles", json!(rs));
    app.toast(format!("Added {}. Pick the profile it should use.", if name.is_empty() { &key } else { &name }), false);
}

pub fn open_picker(app: &mut App) {
    app.modal = Some(Modal::PickGame { list: vec![], search: String::new(), sel: None, loading: true });
    app.spawn("apps:windows", Value::Null, Tag::Windows);
}

/// The "Add a game or app" dialog. Returns true when it should close.
pub fn pick_modal(app: &mut App, ui: &mut Ui, m: &mut Modal) -> bool {
    let Modal::PickGame { list, search, sel, loading } = m else { return true };
    let have: Vec<String> = rules(app).iter().map(|g| exe_key(g["exe"].as_str().unwrap_or(""))).collect();
    ui.label(RichText::new("Add a game or app").font(semi(14.0)).color(TEXT));
    text_input(ui, search, ui.available_width(), "Search running apps…").request_focus();
    let q = search.to_lowercase();
    let mut close = false;
    let mut add = None;
    egui::ScrollArea::vertical().max_height(340.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        if *loading { muted(ui, "Looking for open windows…"); }
        else if list.is_empty() { muted(ui, "No apps with a window are open. Start the game, or use Browse… to choose its .exe."); }
        for (i, a) in list.iter().enumerate() {
            let (name, exe, title, path) = (a["name"].as_str().unwrap_or(""), a["exe"].as_str().unwrap_or(""), a["title"].as_str().unwrap_or(""), a["path"].as_str().unwrap_or(""));
            if !q.is_empty() && !format!("{name} {exe} {title}").to_lowercase().contains(&q) { continue; }
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
            let added = have.contains(&exe.to_string());
            let p = ui.painter().clone();
            if *sel == Some(i) { p.rect(r, 10, accent_a(0.12), Stroke::new(1.0, accent()), StrokeKind::Inside); }
            else if resp.hovered() { p.rect_filled(r, 10, PANEL2); }
            let ir = Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 17.0), vec2(34.0, 34.0));
            paint_app_icon(app, ui, ir, path, name, None);
            let fade = if added { 0.6 } else { 1.0 };
            let g = super::lighting::truncate(&p, name, semi(13.0), r.width() - 130.0);
            p.galley_with_override_text_color(pos2(ir.right() + 12.0, r.top() + 8.0), g, alpha(TEXT, fade));
            let sub = if title != name { title } else { exe };
            let g = super::lighting::truncate(&p, sub, font(11.5), r.width() - 130.0);
            p.galley_with_override_text_color(pos2(ir.right() + 12.0, r.top() + 27.0), g, alpha(TEXT3, fade));
            if added { p.text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, "added", font(11.0), TEXT3); }
            if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
            if resp.clicked() { *sel = Some(i); }
            if resp.double_clicked() { add = Some(a.clone()); }
        }
    });
    muted(ui, "Only apps with an open window are listed. Start the game first, or use Browse.");
    ui.horizontal(|ui| {
        if button(ui, "Browse…", Btn::Ghost, false).clicked() { close = true; app.spawn("apps:browse", Value::Null, Tag::Browse); }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button_en(ui, "Add", Btn::Primary, false, sel.is_some()).clicked() { if let Some(i) = *sel { add = list.get(i).cloned(); } }
            if button(ui, "Cancel", Btn::Ghost, false).clicked() { close = true; }
        });
    });
    if let Some(a) = add { add_game(app, &a); close = true; }
    close
}

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| { h2(ui, "Games & apps", "Lighting that follows what you play. Give a game or app its own profile; it switches when the app starts and back when it closes."); });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(ui, "+ Add game", Btn::Primary, false).clicked() { open_picker(app); }
            if button(ui, "Browse…", Btn::Ghost, false).on_hover_text("Choose a game's .exe file").clicked() { app.spawn("apps:browse", Value::Null, Tag::Browse); }
        });
    });
    ui.add_space(18.0);
    let avail = ui.available_width();
    let stacked = avail < 1000.0;
    let gm_w = if stacked { avail } else { (avail - 14.0) * 0.6 };
    if stacked {
        gaming_card(app, ui, gm_w);
        ui.add_space(14.0);
        now_card(app, ui, avail);
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            gaming_card(app, ui, gm_w);
            now_card(app, ui, avail - gm_w - 14.0);
        });
    }
    ui.add_space(22.0);
    let rs = rules(app);
    ui.horizontal(|ui| {
        h3(ui, "Your games & apps");
        if !rs.is_empty() { muted(ui, &format!("{} {}", rs.len(), if rs.len() == 1 { "app" } else { "apps" })); }
    });
    ui.add_space(12.0);
    grid(app, ui, &rs);
}

fn card(ui: &mut Ui, w: f32, add: impl FnOnce(&mut Ui)) -> egui::Response {
    ui.allocate_ui_with_layout(vec2(w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(12).inner_margin(egui::Margin::symmetric(18, 16)).show(ui, |ui| {
            ui.set_width(w - 36.0);
            ui.set_min_height(150.0);
            ui.spacing_mut().item_spacing.y = 14.0;
            add(ui);
        });
    }).response
}

/// The rounded glyph tile on the Gaming / Schedule cards (`.gm-ico`), lit in the accent colour when on.
pub fn gm_icon(ui: &mut Ui, glyph: &str, on: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
    let p = ui.painter();
    if on {
        p.rect_filled(r.translate(vec2(0.0, 6.0)).expand(3.0), 15, accent_a(0.25));
        gradient_rect(p, r, egui::CornerRadius::same(12), accent(), Color32::from_rgb(0x5b, 0x3d, 0xf5), true);
    } else { p.rect(r, 12, Color32::from_rgb(0x1b, 0x1f, 0x30), Stroke::new(1.0, LINE2), StrokeKind::Inside); }
    p.text(r.center(), Align2::CENTER_CENTER, glyph, font(20.0), if on { Color32::WHITE } else { TEXT3 });
}

pub fn head(ui: &mut Ui, glyph: &str, on: bool, title: &str, sub: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        gm_icon(ui, glyph, on);
        let w = ui.available_width() - 60.0;
        ui.allocate_ui_with_layout(vec2(w, 44.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).font(semi(15.0)).color(TEXT));
            ui.add(egui::Label::new(RichText::new(sub).font(font(12.0)).color(TEXT3)).wrap());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
}

fn gaming_card(app: &mut App, ui: &mut Ui, w: f32) {
    let fps = app.settings()["gamingFps"].as_i64().unwrap_or(0);
    let live = fps > 0 && app.auto["gamingFps"].as_i64().unwrap_or(0) > 0;
    let r = card(ui, w, |ui| {
        head(ui, icon::CONTROLLER, fps > 0, "Gaming mode", "Lowers the frame rate while a fullscreen or borderless game or video is in front, so lighting takes less CPU while you play.", |_| {});
        let opts: Vec<(i64, &str)> = vec![(0, "Off"), (20, "20 fps"), (15, "15 fps"), (10, "10 fps"), (5, "5 fps")];
        if let Some(v) = seg(ui, &fps, &opts, true) { app.set_setting("gamingFps", json!(v)); }
        ui.horizontal(|ui| {
            status_dot(ui, live);
            let normal = app.settings()["fps"].as_i64().unwrap_or(30);
            let t = if fps == 0 { "Off: lighting runs at the normal frame rate in games".to_string() } else if live { format!("Fullscreen app in front: lighting at {} fps", app.auto["gamingFps"]) } else { format!("Waiting for a fullscreen game (normal {normal} fps until then)") };
            ui.label(RichText::new(t).font(font(12.0)).color(if live { OK } else { TEXT3 }));
        });
    });
    if fps > 0 {
        let rect = r.rect;
        let p = ui.painter();
        let c = pos2(rect.right() - 80.0, rect.top() + 10.0);
        glow(p, c, vec2(170.0, 100.0), accent(), 0.18);
    }
}

fn now_card(app: &mut App, ui: &mut Ui, w: f32) {
    let rs = rules(app);
    let a = app.auto.clone();
    let ov = a["override"].clone();
    let first = a["running"].as_array().and_then(|r| r.first()).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let g = if ov.is_object() { rs.iter().find(|x| exe_key(x["exe"].as_str().unwrap_or("")) == first).cloned() } else { None };
    let from_game = ov.is_object() && ov["reason"].as_str().unwrap_or("").ends_with("running");
    let active = app.st["activeProfile"].as_str().unwrap_or("").to_string();
    card(ui, w, |ui| {
        h3(ui, "Right now");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let (title, sub, prof) = if let (true, Some(g)) = (from_game, &g) {
                app_icon(app, ui, g["path"].as_str().unwrap_or(""), &game_name(g), 52.0, None);
                (game_name(g), "is running, so lighting uses ".to_string(), ov["profile"].as_str().unwrap_or("").to_string())
            } else if ov.is_object() {
                app_icon(app, ui, "", "", 52.0, Some((icon::MOON, Color32::from_rgb(0xb9, 0xa6, 0xff))));
                ("Schedule".to_string(), "lighting uses ".to_string(), ov["profile"].as_str().unwrap_or("").to_string())
            } else {
                app_icon(app, ui, "", "", 52.0, Some((icon::LAYERS, ACCENT2)));
                (active.clone(), if rs.is_empty() { "Add a game to switch its lighting automatically".into() } else { "None of your games is running".into() }, String::new())
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title).font(semi(15.0)).color(TEXT));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label(RichText::new(sub).font(font(12.0)).color(TEXT3));
                    if !prof.is_empty() { ui.label(RichText::new(prof).font(semi(12.0)).color(TEXT)); }
                });
            });
        });
        muted(ui, "Checked every 3 seconds. If you switch profile by hand while a game runs, your choice is kept when it closes.");
    });
}

fn grid(app: &mut App, ui: &mut Ui, rs: &[Value]) {
    let names = profile_names(app);
    let running: Vec<String> = app.auto["running"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let avail = ui.available_width();
    let cols = ((avail + 14.0) / 264.0).floor().max(1.0) as usize;
    let w = (avail - 14.0 * (cols - 1) as f32) / cols as f32;
    let mut items: Vec<Option<(usize, Value)>> = rs.iter().cloned().enumerate().map(Some).collect();
    items.push(None);
    let mut remove = None;
    let mut update: Option<(usize, Value)> = None;
    for row in items.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for it in row {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 196.0), Sense::click());
                let p = ui.painter().clone();
                let Some((i, g)) = it else {
                    // "Add a game" tile
                    let hov = resp.hovered();
                    if hov { p.rect_filled(r, 12, accent_a(0.05)); }
                    p.rect_stroke(r, 12, Stroke::new(1.0, if hov { accent() } else { LINE2 }), StrokeKind::Inside);
                    dashed_outline(&p, r, if hov { accent() } else { LINE2 });
                    let c = r.center() - vec2(0.0, 22.0);
                    p.circle_filled(c, 23.0, accent_a(0.14));
                    p.text(c, Align2::CENTER_CENTER, icon::PLUS, font(22.0), Color32::from_rgb(0xb9, 0xa6, 0xff));
                    p.text(c + vec2(0.0, 40.0), Align2::CENTER_CENTER, "Add a game or app", semi(14.0), if hov { TEXT } else { TEXT2 });
                    p.text(c + vec2(0.0, 60.0), Align2::CENTER_CENTER, "Pick from what's running, or browse for its .exe", font(11.5), TEXT3);
                    if hov { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
                    if resp.clicked() { open_picker(app); }
                    continue;
                };
                let key = exe_key(g["exe"].as_str().unwrap_or(""));
                let off = g["enabled"] == json!(false);
                let run = running.contains(&key);
                let prof = g["profile"].as_str().unwrap_or("").to_string();
                let fade = if off { 0.55 } else { 1.0 };
                if run { p.rect_filled(r.translate(vec2(0.0, 8.0)).expand(4.0), 16, alpha(OK, 0.08)); }
                p.rect_filled(r, 12, PANEL);
                let banner = Rect::from_min_size(r.min, vec2(r.width(), 92.0));
                profile_strip(app, ui, &format!("game:{i}:{prof}"), &prof, banner, 0.35);
                super::gradient_v(&p, Rect::from_min_max(pos2(banner.left(), banner.top() + banner.height() * 0.3), banner.max), Color32::TRANSPARENT, PANEL);
                if off { p.rect_filled(banner, 0, alpha(PANEL, 0.45)); }
                rounded_mask(&p, r, 12.0, BG);
                let ir = Rect::from_min_size(pos2(r.left() + 16.0, banner.bottom() - 38.0), vec2(64.0, 64.0));
                p.rect_filled(ir.translate(vec2(0.0, 10.0)).expand(2.0), 18, Color32::from_black_alpha(90));
                paint_app_icon(app, ui, ir, g["path"].as_str().unwrap_or(""), &game_name(g), None);
                if run { badge_rect(&p, pos2(r.right() - 10.0, r.top() + 10.0), Align2::RIGHT_TOP, "● RUNNING", OK, Color32::from_rgba_unmultiplied(8, 10, 16, 180), 9.5); }
                p.rect_stroke(r, 12, Stroke::new(1.0, if run { alpha(OK, 0.55) } else if resp.hovered() { LINE2 } else { LINE }), StrokeKind::Inside);
                let ty = ir.bottom() + 8.0;
                let gname = game_name(g);
                let ng = super::lighting::truncate(&p, &gname, semi(15.0), r.width() - 32.0);
                p.galley_with_override_text_color(pos2(r.left() + 16.0, ty), ng, alpha(TEXT, fade));
                let sub = format!("{key}{}", if g["path"].as_str().unwrap_or("").is_empty() { " · icon appears once it has run" } else { "" });
                let sg = super::lighting::truncate(&p, &sub, font(11.5), r.width() - 32.0);
                p.galley_with_override_text_color(pos2(r.left() + 16.0, ty + 21.0), sg, alpha(TEXT3, fade));
                let foot = Rect::from_min_max(pos2(r.left() + 16.0, r.bottom() - 42.0), pos2(r.right() - 12.0, r.bottom() - 10.0));
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(foot).layout(egui::Layout::left_to_right(egui::Align::Center)));
                c.spacing_mut().item_spacing.x = 8.0;
                c.label(RichText::new("Profile").font(font(12.0)).color(TEXT3));
                let mut opts: Vec<(String, String)> = names.iter().map(|n| (n.clone(), n.clone())).collect();
                if !names.contains(&prof) { opts.insert(0, (prof.clone(), format!("{prof} (missing)"))); }
                let sel_w = (foot.width() - 130.0).max(60.0);
                if let Some(v) = select(&mut c, ("gprof", *i), &prof, &opts, sel_w) { let mut ng = g.clone(); ng["profile"] = json!(v); update = Some((*i, ng)); }
                let mut on = !off;
                if switch(&mut c, &mut on, true) { let mut ng = g.clone(); ng["enabled"] = json!(on); update = Some((*i, ng)); }
                if icon_button(&mut c, icon::X_LG, "Remove").clicked() { remove = Some((*i, gname.clone())); }
            }
        });
        ui.add_space(14.0);
    }
    if let Some((i, ng)) = update { let mut rs = rs.to_vec(); if i < rs.len() { rs[i] = ng; } app.set_setting("appProfiles", json!(rs)); }
    if let Some((i, n)) = remove { app.modal = Some(Modal::Confirm { title: "Remove game".into(), text: format!("Stop switching profile for {n}?"), ok: "Remove".into(), act: ConfirmAct::RemoveGame(i) }); }
}

fn dashed_outline(p: &egui::Painter, r: Rect, c: Color32) {
    // The tile's dashed border: cover the solid one with gaps.
    let step = 10.0;
    let mut x = r.left() + 14.0;
    while x < r.right() - 14.0 {
        p.line_segment([pos2(x + 6.0, r.top() + 0.5), pos2(x + step, r.top() + 0.5)], Stroke::new(1.5, BG));
        p.line_segment([pos2(x + 6.0, r.bottom() - 0.5), pos2(x + step, r.bottom() - 0.5)], Stroke::new(1.5, BG));
        x += step;
    }
    let mut y = r.top() + 14.0;
    while y < r.bottom() - 14.0 {
        p.line_segment([pos2(r.left() + 0.5, y + 6.0), pos2(r.left() + 0.5, y + step)], Stroke::new(1.5, BG));
        p.line_segment([pos2(r.right() - 0.5, y + 6.0), pos2(r.right() - 0.5, y + step)], Stroke::new(1.5, BG));
        y += step;
    }
    let _ = c;
}
