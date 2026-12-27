//! Profiles page: a card per profile with a live preview of its effect.

use eframe::egui::{self, pos2, vec2, Align2, Rect, RichText, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::theme::*;
use super::{App, ConfirmAct, Modal, PromptAct, Tag};

/// The stored settings of a profile (the active one is live, others come from the summaries).
pub fn profile_data(app: &App, name: &str) -> Option<Value> {
    if app.st["activeProfile"].as_str() == Some(name) { Some(app.prof().clone()) } else { app.st["summaries"].get(name).cloned() }
}

/// Paints the live strip of a profile's sync effect into `rect`.
pub fn profile_strip(app: &mut App, ui: &Ui, key: &str, name: &str, rect: Rect, min_bright: f32) {
    let Some(pr) = profile_data(app, name) else { ui.painter().rect_filled(rect, 0, DEEP); return };
    let g = &pr["global"];
    let cols = app.preview(key, g["effect"].as_str().unwrap_or("static"), &g["params"], 48);
    let bright = (pr["brightness"].as_f64().unwrap_or(100.0) as f32 / 100.0).max(min_bright);
    led_strip(ui.painter(), rect, &cols, bright);
}

pub fn profile_names(app: &App) -> Vec<String> { app.st["profiles"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default() }

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Profiles").font(bold(22.0)).color(TEXT));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                text2(ui, "Each profile stores effects, per-device modes and brightness. Switch instantly with");
                let d = app.st["keybinds"]["profileDigits"].as_str().unwrap_or("CommandOrControl+Alt").to_string();
                kbd_row(ui, &format!("{d}+1"));
                text2(ui, "…");
                kbd(ui, "9");
                text2(ui, ".");
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(ui, "+ New profile", Btn::Primary, false).clicked() {
                app.modal = Some(Modal::Prompt { title: "New profile".into(), value: "My profile".into(), ok: "Create".into(), act: PromptAct::New, focus: true });
            }
            if button(ui, "Import…", Btn::Ghost, false).clicked() { app.spawn("profiles:import", Value::Null, Tag::Imported); }
        });
    });
    ui.add_space(18.0);
    let names = profile_names(app);
    let active = app.st["activeProfile"].as_str().unwrap_or("").to_string();
    let digits = app.st["keybinds"]["profileDigits"].as_str().unwrap_or("").to_string();
    let hk = app.sbool("hotkeys") && !digits.is_empty();
    let avail = ui.available_width();
    let cols = ((avail + 14.0) / 314.0).floor().max(1.0) as usize;
    let w = (avail - 14.0 * (cols - 1) as f32) / cols as f32;
    let indexed: Vec<(usize, String)> = names.iter().cloned().enumerate().collect();
    for row in indexed.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for (i, n) in row {
                let is_active = *n == active;
                let (r, resp) = ui.allocate_exact_size(vec2(w, 164.0), Sense::click());
                let p = ui.painter().clone();
                if is_active { p.rect_filled(r.translate(vec2(0.0, 8.0)).expand(4.0), 16, accent_a(0.12)); }
                p.rect_filled(r, 12, PANEL);
                let strip = Rect::from_min_size(r.min, vec2(r.width(), 70.0));
                profile_strip(app, ui, &format!("prof:{n}"), n, strip, 0.0);
                rounded_mask(&p, r, 12.0, BG);
                p.rect_stroke(r, 12, Stroke::new(if is_active { 2.0 } else { 1.0 }, if is_active { accent() } else { LINE }), StrokeKind::Inside);
                // Name, ACTIVE tag and shortcut.
                let y = strip.bottom() + 12.0;
                let ng = super::lighting::truncate(&p, n, semi(15.0), r.width() - 190.0);
                let nw = ng.size().x;
                p.galley_with_override_text_color(pos2(r.left() + 14.0, y), ng, TEXT);
                if is_active { badge_rect(&p, pos2(r.left() + 22.0 + nw, y + 10.0), Align2::LEFT_CENTER, "ACTIVE", egui::Color32::WHITE, accent(), 9.5); }
                if hk && *i < 9 {
                    p.text(pos2(r.right() - 14.0, y + 10.0), Align2::RIGHT_CENTER, format!("{} + {}", kbd_text(&digits), i + 1), mono(11.0), TEXT2);
                }
                let sub = profile_data(app, n).map(|pr| {
                    let ndev = pr["devices"].as_object().map(|o| o.values().filter(|x| x["mode"] == json!("hardware")).count()).unwrap_or(0);
                    format!("{} · {}% brightness{}{}", app.effect_name(pr["global"]["effect"].as_str().unwrap_or("")), pr["brightness"].as_f64().unwrap_or(100.0), if pr["span"].as_bool().unwrap_or(false) { " · spanning" } else { "" }, if ndev > 0 { format!(" · {ndev} HW mode") } else { String::new() })
                }).unwrap_or_default();
                p.text(pos2(r.left() + 14.0, y + 26.0), Align2::LEFT_TOP, sub, font(12.0), TEXT3);
                let bar = Rect::from_min_max(pos2(r.left(), r.bottom() - 46.0), r.max);
                p.line_segment([bar.left_top() + vec2(1.0, 0.0), bar.right_top() - vec2(1.0, 0.0)], Stroke::new(1.0, LINE));
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(10.0, 8.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                c.spacing_mut().item_spacing.x = 4.0;
                if !is_active && button(&mut c, "Activate", Btn::Primary, true).clicked() { app.call("profiles:activate", json!(n)); }
                let mut act = None;
                c.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if icon_button(ui, icon::TRASH, "Delete").clicked() { act = Some("delete"); }
                    if icon_button(ui, icon::DOWNLOAD, "Export to file").clicked() { act = Some("export"); }
                    if icon_button(ui, icon::COPY, "Duplicate").clicked() { act = Some("dup"); }
                    if icon_button(ui, icon::PENCIL, "Rename").clicked() { act = Some("rename"); }
                    if icon_button(ui, icon::ARROW_DOWN, "Move down").clicked() { act = Some("down"); }
                    if icon_button(ui, icon::ARROW_UP, "Move up").clicked() { act = Some("up"); }
                });
                if resp.double_clicked() { app.call("profiles:activate", json!(n)); }
                if let Some(a) = act { action(app, a, n, names.len()); }
            }
        });
        ui.add_space(14.0);
    }
}

fn action(app: &mut App, a: &str, n: &str, count: usize) {
    match a {
        "up" | "down" => app.call("profiles:move", json!({ "name": n, "dir": if a == "up" { -1 } else { 1 } })),
        "rename" => app.modal = Some(Modal::Prompt { title: "Rename profile".into(), value: n.into(), ok: "Save".into(), act: PromptAct::Rename(n.into()), focus: true }),
        "dup" => app.modal = Some(Modal::Prompt { title: "Duplicate profile".into(), value: format!("{n} copy"), ok: "Create".into(), act: PromptAct::Duplicate(n.into()), focus: true }),
        "export" => app.spawn("profiles:export", json!(n), Tag::Exported),
        "delete" => {
            if count <= 1 { app.toast("You need at least one profile", true); }
            else { app.modal = Some(Modal::Confirm { title: "Delete profile".into(), text: format!("Delete “{n}”? This cannot be undone."), ok: "Delete".into(), act: ConfirmAct::DeleteProfile(n.into()) }); }
        }
        _ => {}
    }
}
