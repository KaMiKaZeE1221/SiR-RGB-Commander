//! Devices page: how each device is driven (software effects, a hardware mode, or not at all), brightness,
//! white balance, colour order, update rate and the LED count of each zone.

use eframe::egui::{self, pos2, vec2, Color32, RichText, Stroke, Ui};
use serde_json::{json, Value};

use super::lighting::{color_swatch_picker, dev_cfg};
use super::theme::*;
use super::{App, Tag};

const SPEED: u64 = 1;
const DIR_LR: u64 = 2;
const DIR_UD: u64 = 4;
const DIR_HV: u64 = 8;
const BRIGHTNESS: u64 = 16;
const DIRS: [(i64, &str); 6] = [(0, "Left"), (1, "Right"), (2, "Up"), (3, "Down"), (4, "Horizontal"), (5, "Vertical")];

pub fn type_icon(t: &str) -> &'static str {
    match t {
        "Motherboard" => icon::MOTHERBOARD, "DRAM" => icon::MEMORY, "GPU" => icon::GPU, "Cooler" => icon::FAN, "LED Strip" => icon::LAMP,
        "Keyboard" => icon::KEYBOARD, "Mouse" => icon::MOUSE, "Mousemat" => icon::GRID, "Headset" => icon::HEADPHONES, "Speaker" => icon::SPEAKER,
        "Light" => icon::LIGHTBULB, "Case" => icon::PC, "Gamepad" => icon::JOYSTICK, "Storage" => icon::HDD, "Monitor" => icon::DISPLAY, _ => icon::CPU,
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| { h2(ui, "Devices", "Choose how each device is driven, tune brightness and white balance, and set the LED count of any zone."); });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(ui, "Rescan devices", Btn::Ghost, false).clicked() { app.call("devices:rescan", Value::Null); app.toast("Rescanning devices…", false); }
        });
    });
    ui.add_space(18.0);
    let devs = app.devices();
    if devs.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| { muted(ui, if app.st["status"]["connected"].as_bool().unwrap_or(false) { "No supported RGB devices were found." } else { "Scanning hardware…" }); });
        return;
    }
    let avail = ui.available_width();
    let cols = ((avail + 14.0) / 574.0).floor().max(1.0) as usize;
    let w = (avail - 14.0 * (cols - 1) as f32) / cols as f32;
    for row in devs.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for d in row {
                ui.allocate_ui_with_layout(vec2(w, 10.0), egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(w); ui.set_max_width(w); device_card(app, ui, d); });
            }
        });
        ui.add_space(14.0);
    }
}

fn kv(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(130.0, 30.0), egui::Sense::hover());
        ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, label, semi(12.0), TEXT2);
        add(ui);
    });
}

fn patch(app: &mut App, d: &Value, p: Value) {
    let key = d["key"].as_str().unwrap_or("").to_string();
    if !app.st["profile"]["devices"].is_object() { app.st["profile"]["devices"] = json!({}); }
    let mut cur = dev_cfg(app, d);
    if let (Some(c), Some(pp)) = (cur.as_object_mut(), p.as_object()) { for (k, v) in pp { c.insert(k.clone(), v.clone()); } }
    app.st["profile"]["devices"][&key] = cur;
    app.call("device:set", json!({ "key": key, "patch": p }));
}

fn slider_row(ui: &mut Ui, v: &mut f64, min: f64, max: f64, color: Color32, text: String) -> egui::Response {
    let w = ui.available_width() - 80.0;
    let r = slider(ui, v, min, max, 1.0, w.max(80.0), color);
    ui.label(RichText::new(text).font(font(12.5)).color(TEXT2));
    r
}

fn device_card(app: &mut App, ui: &mut Ui, d: &Value) {
    let cfg = dev_cfg(app, d);
    let key = d["key"].as_str().unwrap_or("").to_string();
    let mode = cfg["mode"].as_str().unwrap_or("software").to_string();
    let modes = d["modes"].as_array().cloned().unwrap_or_default();
    let hw_modes: Vec<Value> = modes.iter().filter(|m| !m["name"].as_str().unwrap_or("").eq_ignore_ascii_case("direct")).cloned().collect();
    let per_led = d["perLed"].as_bool().unwrap_or(false);
    egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let card = ui.max_rect();
        ui.spacing_mut().item_spacing.y = 0.0;
        // Head
        let head = egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 14)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (r, _) = ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::hover());
                ui.painter().rect(r, 11, INPUT, Stroke::new(1.0, LINE2), egui::StrokeKind::Inside);
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, type_icon(d["type"].as_str().unwrap_or("")), font(19.0), TEXT2);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(2.0);
                    ui.label(RichText::new(d["name"].as_str().unwrap_or("")).font(semi(15.0)).color(TEXT));
                    ui.add(egui::Label::new(RichText::new({ let n = d["ledCount"].as_u64().unwrap_or(0); format!("{} · {} · {n} LED{} · {} mode{}", d["vendor"].as_str().unwrap_or(""), d["type"].as_str().unwrap_or(""), if n == 1 { "" } else { "s" }, modes.len(), if modes.len() == 1 { "" } else { "s" }) }).font(font(12.0)).color(TEXT3)).truncate());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, "Identify", Btn::Ghost, true).on_hover_text("Flash this device white").clicked() {
                        app.call("device:identify", json!(key));
                        app.toast(format!("Flashing {}", d["name"].as_str().unwrap_or("")), false);
                    }
                    let b = &app.st["battery"][key.as_str()];
                    if let Some(pct) = b["percent"].as_u64() {
                        let charging = b["charging"] == json!(true);
                        ui.add_space(4.0);
                        let (r, resp) = ui.allocate_exact_size(vec2(64.0, 28.0), egui::Sense::hover());
                        paint_battery(ui.painter(), r.right(), r.center().y, pct, charging, 12.5);
                        resp.on_hover_text(if charging { format!("Battery {pct}%, charging") } else { format!("Battery {pct}%") });
                    }
                });
            });
        });
        let hr = head.response.rect;
        ui.painter().line_segment([pos2(card.left(), hr.bottom()), pos2(card.right(), hr.bottom())], Stroke::new(1.0, LINE));
        // Body
        egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 12.0;
            kv(ui, "Control", |ui| {
                let mut opts: Vec<(String, &str)> = vec![("software".into(), "Software effects")];
                if !hw_modes.is_empty() { opts.push(("hardware".into(), "Hardware mode")); }
                opts.push(("untouched".into(), "Don't control"));
                let disabled: Vec<usize> = if per_led { vec![] } else { vec![0] };
                if let Some(m) = seg_en(ui, &mode, &opts, true, &disabled) { patch(app, d, json!({ "mode": m })); }
            });
            if mode == "hardware" { hw_box(app, ui, d, &cfg, &hw_modes); }
            if mode == "software" {
                let mut b = cfg["brightness"].as_f64().unwrap_or(100.0);
                kv(ui, "Brightness", |ui| { let t = format!("{}%", b.round()); if slider_row(ui, &mut b, 0.0, 100.0, accent(), t).changed() { patch(app, d, json!({ "brightness": b.round() })); } });
                let bal: Vec<f64> = cfg["balance"].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(100.0)).collect()).unwrap_or(vec![100.0; 3]);
                let colors = [Color32::from_rgb(0xff, 0x4d, 0x6d), Color32::from_rgb(0x2e, 0xe5, 0x9d), Color32::from_rgb(0x3d, 0x8b, 0xff)];
                kv(ui, "White balance", |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for i in 0..3 {
                            let mut v = *bal.get(i).unwrap_or(&100.0);
                            ui.horizontal(|ui| {
                                let t = format!("{} {}%", ["R", "G", "B"][i], v.round()); if slider_row(ui, &mut v, 0.0, 100.0, colors[i], t).changed() {
                                    let mut nb = bal.clone(); nb.resize(3, 100.0); nb[i] = v.round();
                                    patch(app, d, json!({ "balance": nb }));
                                }
                            });
                        }
                    });
                });
                let mut rev = cfg["reverse"].as_bool().unwrap_or(false);
                kv(ui, "Direction", |ui| { if switch_label(ui, &mut rev, "Reverse LED order") { patch(app, d, json!({ "reverse": rev })); } });
                let order = app.settings()["colorOrder"][&key].as_str().unwrap_or("RGB").to_string();
                kv(ui, "Colour order", |ui| {
                    let opts: Vec<(&str, &str)> = ["RGB", "GRB", "BRG", "RBG", "GBR", "BGR"].iter().map(|o| (*o, *o)).collect();
                    if let Some(v) = select_str(ui, ("order", &key), &order, &opts, 100.0) {
                        let mut m = app.settings()["colorOrder"].as_object().cloned().unwrap_or_default();
                        m.insert(key.clone(), json!(v));
                        app.set_setting("colorOrder", Value::Object(m));
                    }
                    muted(ui, "Change this if red shows as another colour");
                });
                let rate = app.settings()["maxRate"][&key].as_i64().unwrap_or(0);
                kv(ui, "Update rate", |ui| {
                    let opts: Vec<(i64, String)> = [(0, "Full"), (20, "20 fps"), (10, "10 fps"), (5, "5 fps"), (3, "3 fps"), (2, "2 fps"), (1, "1 fps")].iter().map(|(v, l)| (*v, l.to_string())).collect();
                    if let Some(v) = select(ui, ("rate", &key), &rate, &opts, 100.0) {
                        let mut m = app.settings()["maxRate"].as_object().cloned().unwrap_or_default();
                        if v != 0 { m.insert(key.clone(), json!(v)); } else { m.remove(&key); }
                        app.set_setting("maxRate", Value::Object(m));
                    }
                    muted(ui, "Lower uses less CPU; animations look less smooth");
                });
            }
            zones_table(app, ui, d);
            let zones = d["zones"].as_array().cloned().unwrap_or_default();
            let resizable = zones.iter().any(|z| z["min"] != z["max"]);
            let single = zones.iter().any(|z| z["fixed"].as_bool().unwrap_or(false) && z["physical"].as_u64() == Some(1));
            ui.label(RichText::new(format!("{}You can give any zone a custom LED count so effects spread across it the way it looks on your desk. {}",
                if resizable { "Addressable headers: set the LED count to match what is plugged in (fans, strips). " } else { "" },
                if single { "Zones whose controller only takes one colour show the colour at their centre." } else { "Extra LEDs are mapped onto the real ones." })).font(font(12.0)).color(TEXT3));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let meta = |ui: &mut Ui, k: &str, v: &str| {
                    if v.is_empty() { return; }
                    // One label per item, so a long location wraps inside the card instead of widening it.
                    let mut job = egui::text::LayoutJob::default();
                    job.append(k, 0.0, egui::TextFormat::simple(semi(11.0), TEXT2));
                    job.append(v, 5.0, egui::TextFormat::simple(font(11.0), TEXT3));
                    ui.add(egui::Label::new(job).wrap());
                };
                let loc = d["location"].as_str().unwrap_or("");
                let loc = if loc.chars().count() > 48 { format!("{}…", loc.chars().take(48).collect::<String>()) } else { loc.to_string() };
                meta(ui, "Location", &loc);
                meta(ui, "Firmware", d["version"].as_str().unwrap_or(""));
                meta(ui, "Serial", d["serial"].as_str().unwrap_or(""));
            });
        });
    });
}

fn hw_box(app: &mut App, ui: &mut Ui, d: &Value, cfg: &Value, hw_modes: &[Value]) {
    let hw = if cfg["hw"].is_object() { cfg["hw"].clone() } else { json!({}) };
    let Some(m) = hw_modes.iter().find(|x| x["name"] == hw["mode"]).or(hw_modes.first()).cloned() else { return };
    let mname = m["name"].as_str().unwrap_or("").to_string();
    let flags = m["flags"].as_u64().unwrap_or(0);
    let key = d["key"].as_str().unwrap_or("").to_string();
    let with = |patch: Value| -> Value { let mut h = hw.clone(); h["mode"] = json!(mname); if let (Some(o), Some(p)) = (h.as_object_mut(), patch.as_object()) { for (k, v) in p { o.insert(k.clone(), v.clone()); } } json!({ "hw": h }) };
    egui::Frame::new().fill(DEEP).stroke(Stroke::new(1.0, LINE)).corner_radius(10).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;
        kv(ui, "Mode", |ui| {
            let opts: Vec<(String, String)> = hw_modes.iter().map(|x| (x["name"].as_str().unwrap_or("").to_string(), x["name"].as_str().unwrap_or("").to_string())).collect();
            if let Some(v) = select(ui, ("hwmode", &key), &mname, &opts, ui.available_width() - 8.0) {
                if let Some(nm) = hw_modes.iter().find(|x| x["name"] == json!(v)) {
                    patch(app, d, json!({ "hw": { "mode": nm["name"], "speed": nm["speed"], "brightness": nm["brightness"], "direction": nm["direction"], "colors": nm["colors"] } }));
                }
            }
        });
        let (smin, smax) = (m["speedMin"].as_f64().unwrap_or(0.0), m["speedMax"].as_f64().unwrap_or(0.0));
        let (lo, hi) = (smin.min(smax), smin.max(smax));
        if flags & SPEED != 0 && hi > lo {
            let mut v = hw["speed"].as_f64().or(m["speed"].as_f64()).unwrap_or(lo);
            // Some devices count speed down (lower number = faster): show the slider so right is always faster.
            let inv = smin > smax;
            let mut shown = if inv { hi + lo - v } else { v };
            kv(ui, "Speed", |ui| {
                let pct = ((shown - lo) / (hi - lo) * 100.0).round();
                if slider_row(ui, &mut shown, lo, hi, accent(), format!("{pct}%")).changed() {
                    v = if inv { hi + lo - shown } else { shown };
                    patch(app, d, with(json!({ "speed": v.round() })));
                }
            });
        }
        let (bmin, bmax) = (m["brightnessMin"].as_f64().unwrap_or(0.0), m["brightnessMax"].as_f64().unwrap_or(0.0));
        if flags & BRIGHTNESS != 0 && bmax > bmin {
            let mut v = hw["brightness"].as_f64().or(m["brightness"].as_f64()).unwrap_or(bmax);
            kv(ui, "Brightness", |ui| {
                let pct = ((v - bmin) / (bmax - bmin) * 100.0).round();
                if slider_row(ui, &mut v, bmin, bmax, accent(), format!("{pct}%")).changed() { patch(app, d, with(json!({ "brightness": v.round() }))); }
            });
        }
        let dirs: Vec<(i64, String)> = DIRS.iter().filter(|(v, _)| (*v <= 1 && flags & DIR_LR != 0) || ((*v == 2 || *v == 3) && flags & DIR_UD != 0) || (*v >= 4 && flags & DIR_HV != 0)).map(|(v, l)| (*v, l.to_string())).collect();
        if !dirs.is_empty() {
            let cur = hw["direction"].as_i64().or(m["direction"].as_i64()).unwrap_or(0);
            kv(ui, "Direction", |ui| { if let Some(v) = select(ui, ("hwdir", &key), &cur, &dirs, 160.0) { patch(app, d, with(json!({ "direction": v }))); } });
        }
        let cmax = m["colorsMax"].as_u64().unwrap_or(0) as usize;
        if m["colorMode"].as_u64() == Some(2) && cmax > 0 {
            let mut cols: Vec<String> = hw["colors"].as_array().filter(|a| !a.is_empty()).or(m["colors"].as_array()).map(|a| a.iter().filter_map(|c| c.as_str().map(String::from)).collect()).unwrap_or_default();
            cols.truncate(cmax);
            kv(ui, "Colors", |ui| {
                let mut changed = false;
                for i in 0..cols.len() {
                    let c = hex(&cols[i]).unwrap_or(Color32::WHITE);
                    let (_, picked) = color_swatch_picker(app, ui, &format!("hw:{key}:{i}"), c, false);
                    if let Some(nc) = picked { cols[i] = to_hex(nc); changed = true; }
                }
                if changed { patch(app, d, with(json!({ "colors": cols }))); }
            });
        }
        muted(ui, "Hardware modes run on the device's own controller, so they keep going even when this app is closed.");
    });
}

/// A one-line grey note that never wraps (inside the zone table, where wrapping squeezed it to a letter per line).
fn note1(ui: &mut Ui, text: &str) { ui.add(egui::Label::new(RichText::new(text).font(font(12.0)).color(TEXT3)).extend()); }

fn zones_table(app: &mut App, ui: &mut Ui, d: &Value) {
    let key = d["key"].as_str().unwrap_or("").to_string();
    let zones = d["zones"].as_array().cloned().unwrap_or_default();
    egui::Grid::new(("zones", &key)).num_columns(3).spacing(vec2(16.0, 6.0)).min_col_width(60.0).show(ui, |ui| {
        for h in ["Zone", "LEDs", "Type"] { ui.label(RichText::new(h).font(semi(12.0)).color(TEXT3)); }
        ui.end_row();
        for z in &zones {
            let zname = z["name"].as_str().unwrap_or("").to_string();
            ui.label(RichText::new(&zname).font(font(12.0)).color(TEXT));
            ui.horizontal(|ui| {
                let fixed = z["fixed"].as_bool().unwrap_or(false);
                let (min, max) = if fixed { (1, 300) } else { (z["min"].as_i64().unwrap_or(0), z["max"].as_i64().unwrap_or(0)) };
                let ek = format!("zone:{key}:{zname}");
                let mut s = app.edits.get(&ek).cloned().unwrap_or_else(|| z["count"].to_string());
                let r = ui.add(egui::TextEdit::singleline(&mut s).desired_width(48.0).margin(egui::Margin::symmetric(8, 0)).min_size(vec2(64.0, 28.0)).align(egui::Align2::LEFT_CENTER));
                if r.changed() { app.edits.insert(ek.clone(), s.clone()); }
                if r.lost_focus() {
                    app.edits.remove(&ek);
                    if let Ok(n) = s.trim().parse::<f64>() {
                        let v = (n.round() as i64).clamp(min, max);
                        if Some(v) != z["count"].as_i64() {
                            app.spawn("zone:resize", json!({ "deviceKey": key, "zone": zname, "count": v }), Tag::Toast(format!("{zname}: {v} LEDs")));
                        }
                    }
                }
                if fixed {
                    if z["virtual"].as_bool().unwrap_or(false) {
                        note1(ui, &format!("custom · hardware has {}", z["physical"]));
                        if ui.add(egui::Label::new(RichText::new("reset").font(font(12.0)).color(accent())).sense(egui::Sense::click())).clicked() {
                            app.spawn("zone:resize", json!({ "deviceKey": key, "zone": zname, "count": null }), Tag::Toast(format!("{zname}: back to the hardware LED count")));
                        }
                    } else { note1(ui, "hardware count"); }
                } else { note1(ui, &format!("max {max}")); }
            });
            ui.label(RichText::new(["Single", "Linear", "Matrix"].get(z["type"].as_u64().unwrap_or(9) as usize).copied().unwrap_or("—")).font(font(12.0)).color(TEXT2));
            ui.end_row();
        }
    });
}
