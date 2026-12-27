//! Hardware page: everything detected in this PC and whether its lighting can be controlled.

use eframe::egui::{self, vec2, Color32, RichText, Stroke, Ui};
use serde_json::Value;

use super::theme::*;
use super::{App, Tag};

fn badge_colors(kind: &str) -> (Color32, Color32, &'static str) {
    match kind {
        "controlled" => (OK, alpha(OK, 0.12), "Controlled"),
        "unsupported" => (WARN, alpha(WARN, 0.12), "RGB, no software control"),
        "unknown" => (Color32::from_rgb(0xff, 0x80, 0x98), alpha(BAD, 0.1), "Not detected"),
        _ => (TEXT3, Color32::from_rgb(0x1d, 0x21, 0x31), "No RGB"),
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| { h2(ui, "Hardware", "Everything detected in this PC, and whether its lighting can be controlled from software."); });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button_en(ui, "Scan again", Btn::Ghost, false, !app.hw_busy).clicked() { app.scan_hardware(); }
            if button_en(ui, "Report a device…", Btn::Ghost, false, !app.exporting).on_hover_text("Saves the device list, then opens a pre-filled GitHub issue to ask for support for a device").clicked() {
                app.exporting = true;
                app.toast("Save the device list first, then attach it to the issue that opens", false);
                app.spawn("devices:export", Value::Null, Tag::Export { report: true });
            }
            if button_en(ui, if app.exporting { "Collecting…" } else { "Export device list…" }, Btn::Ghost, false, !app.exporting).on_hover_text("Saves every USB, HID and PCI device with its IDs to a file, so support for unsupported devices can be added").clicked() {
                app.exporting = true;
                app.spawn("devices:export", Value::Null, Tag::Export { report: false });
            }
        });
    });
    ui.add_space(18.0);
    ui.horizontal(|ui| { for k in ["controlled", "unsupported", "unknown", "none"] { let (fg, bg, l) = badge_colors(k); badge(ui, l, fg, bg); } });
    ui.add_space(14.0);
    if app.hw_busy || app.hw.is_none() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| { muted(ui, "Scanning hardware… this takes a few seconds."); });
        return;
    }
    let hw = app.hw.clone().unwrap_or_default();
    if let Some(e) = hw["error"].as_str() { ui.vertical_centered(|ui| { muted(ui, &format!("Scan failed: {e}")); }); return; }
    let conflicts: Vec<String> = hw["conflicts"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    if !conflicts.is_empty() {
        egui::Frame::new().fill(alpha(WARN, 0.07)).stroke(Stroke::new(1.0, alpha(WARN, 0.3))).corner_radius(10).inner_margin(egui::Margin::symmetric(14, 12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(RichText::new("Other RGB software is running: ").font(semi(13.0)).color(Color32::from_rgb(0xff, 0xe1, 0xb0)));
                ui.label(RichText::new(format!("{}.", conflicts.join(", "))).font(font(13.0)).color(Color32::from_rgb(0xff, 0xd0, 0x8a)));
            });
            ui.label(RichText::new("These apps can fight with SiR RGB Commander over the same devices (flicker, colors snapping back). For best results, disable their lighting control or quit them.").font(font(13.0)).color(Color32::from_rgb(0xff, 0xd0, 0x8a)));
        });
        ui.add_space(16.0);
    }
    let items = hw["items"].as_array().cloned().unwrap_or_default();
    let total = items.len();
    let ctl = items.iter().filter(|i| i["rgb"] == "controlled").count();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        text2(ui, &format!("{} · {total} components · ", hw["os"].as_str().unwrap_or("")));
        ui.label(RichText::new(format!("{ctl} with controllable RGB")).font(semi(13.0)).color(OK));
    });
    ui.add_space(18.0);
    let order = ["Motherboard", "CPU", "Graphics", "Memory", "Sound card", "Power supply", "USB device", "Storage", "Audio"];
    let mut cats: Vec<String> = vec![];
    for it in &items { let c = it["category"].as_str().unwrap_or("").to_string(); if !cats.contains(&c) { cats.push(c); } }
    cats.sort_by_key(|c| order.iter().position(|o| o == c).unwrap_or(99));
    for c in cats {
        h3(ui, &c);
        ui.add_space(8.0);
        for it in items.iter().filter(|i| i["category"].as_str() == Some(&c)) {
            egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(10).inner_margin(egui::Margin::symmetric(14, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(it["name"].as_str().unwrap_or("")).font(semi(13.0)).color(TEXT));
                        ui.label(RichText::new(it["detail"].as_str().unwrap_or("")).font(font(12.0)).color(TEXT3));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { let (fg, bg, l) = badge_colors(it["rgb"].as_str().unwrap_or("none")); badge(ui, l, fg, bg); });
                });
                if let Some(n) = it["note"].as_str().filter(|n| !n.is_empty()) { ui.add(egui::Label::new(RichText::new(n).font(font(12.0)).color(TEXT2)).wrap()); }
            });
            ui.add_space(6.0);
        }
        ui.add_space(12.0);
    }
    let _ = vec2;
}
