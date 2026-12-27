//! Colours, fonts and the small widget kit that gives the native window the same look as the old web UI
//! (dark navy panels, violet accent, rounded controls, Segoe UI text and Bootstrap Icons glyphs).
#![allow(dead_code)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use eframe::egui::{
    self, epaint::Mesh, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Frame, Margin, Pos2, Rect,
    Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

const ICON_FONT: &[u8] = include_bytes!("../../assets/bootstrap-icons.ttf");

pub const BG: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x12);
pub const BG2: Color32 = Color32::from_rgb(0x10, 0x12, 0x1b);
pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x17, 0x24);
pub const PANEL2: Color32 = Color32::from_rgb(0x1a, 0x1e, 0x2e);
pub const INPUT: Color32 = Color32::from_rgb(0x0e, 0x10, 0x19);
pub const DEEP: Color32 = Color32::from_rgb(0x0f, 0x11, 0x1a);
pub const LINE: Color32 = Color32::from_rgb(0x24, 0x2a, 0x3d);
pub const LINE2: Color32 = Color32::from_rgb(0x2f, 0x36, 0x4d);
pub const TRACK: Color32 = Color32::from_rgb(0x26, 0x2c, 0x40);
pub const HOVER: Color32 = Color32::from_rgb(0x1f, 0x24, 0x36);
pub const TEXT: Color32 = Color32::from_rgb(0xe8, 0xea, 0xf3);
pub const TEXT2: Color32 = Color32::from_rgb(0x9a, 0xa1, 0xb9);
pub const TEXT3: Color32 = Color32::from_rgb(0x64, 0x6b, 0x85);
pub const ACCENT2: Color32 = Color32::from_rgb(0x00, 0xd4, 0xff);
pub const OK: Color32 = Color32::from_rgb(0x2e, 0xe5, 0x9d);
pub const WARN: Color32 = Color32::from_rgb(0xff, 0xb5, 0x47);
pub const BAD: Color32 = Color32::from_rgb(0xff, 0x4d, 0x6d);
pub const RAINBOW: [Color32; 7] = [
    Color32::from_rgb(0xff, 0x2d, 0x75), Color32::from_rgb(0xff, 0x8a, 0x00), Color32::from_rgb(0xff, 0xe6, 0x00), Color32::from_rgb(0x2e, 0xe5, 0x9d),
    Color32::from_rgb(0x00, 0xd4, 0xff), Color32::from_rgb(0x7c, 0x5c, 0xff), Color32::from_rgb(0xff, 0x2d, 0xd0),
];

static ACCENT: AtomicU32 = AtomicU32::new(0x7c5cff);
/// The user's accent colour (Settings > Accent color).
pub fn accent() -> Color32 { let v = ACCENT.load(Ordering::Relaxed); Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8) }
pub fn set_accent(c: Color32) { ACCENT.store(((c.r() as u32) << 16) | ((c.g() as u32) << 8) | c.b() as u32, Ordering::Relaxed); }
/// The accent at a given opacity (0..1).
pub fn accent_a(a: f32) -> Color32 { alpha(accent(), a) }
/// The deeper end of accent gradients: the accent itself, a little darker (never a fixed purple).
pub fn accent_deep() -> Color32 { mix(accent(), Color32::BLACK, 0.25) }
/// True when the accent is so light that white text or icons on it would not show.
pub fn accent_light() -> bool { let c = accent(); 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32 > 150.0 }
/// Text and icon colour to draw on top of an accent fill.
pub fn on_accent() -> Color32 { if accent_light() { Color32::from_rgb(0x12, 0x14, 0x1d) } else { Color32::WHITE } }
/// Accent used as text or an icon on the dark panels: very light accents are kept readable as they are.
pub fn alpha(c: Color32, a: f32) -> Color32 { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8) }
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}
pub fn hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 { return None; }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}
pub fn to_hex(c: Color32) -> String { format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()) }
pub fn rgbf(c: [f32; 3]) -> Color32 { Color32::from_rgb(c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8) }

/// Bootstrap Icons 1.11 code points.
pub mod icon {
    pub const LIGHTBULB: &str = "\u{F46B}";
    pub const CPU: &str = "\u{F2D6}";
    pub const COLLECTION: &str = "\u{F2CC}";
    pub const CONTROLLER: &str = "\u{F2D4}";
    pub const CLOCK: &str = "\u{F293}";
    pub const MOTHERBOARD: &str = "\u{F6E7}";
    pub const GEAR: &str = "\u{F3E5}";
    pub const SUN_FILL: &str = "\u{F5A1}";
    pub const POWER: &str = "\u{F4FF}";
    pub const MOON: &str = "\u{F496}";
    pub const LAYERS: &str = "\u{F45B}";
    pub const LOCK: &str = "\u{F47B}";
    pub const X: &str = "\u{F62A}";
    pub const X_LG: &str = "\u{F659}";
    pub const CHEVRON_DOWN: &str = "\u{F282}";
    pub const ARROW_UP: &str = "\u{F148}";
    pub const ARROW_DOWN: &str = "\u{F128}";
    pub const PENCIL: &str = "\u{F4CB}";
    pub const COPY: &str = "\u{F759}";
    pub const DOWNLOAD: &str = "\u{F30A}";
    pub const TRASH: &str = "\u{F78B}";
    pub const PLUS: &str = "\u{F64D}";
    pub const SEARCH: &str = "\u{F52A}";
    pub const MUSIC: &str = "\u{F49E}";
    pub const CHECK: &str = "\u{F633}";
    pub const LIGHTNING: &str = "\u{F46C}";
    pub const WARN: &str = "\u{F33A}";
    pub const FAN: &str = "\u{F670}";
    pub const GPU: &str = "\u{F6E2}";
    pub const MEMORY: &str = "\u{F6E3}";
    pub const KEYBOARD: &str = "\u{F451}";
    pub const MOUSE: &str = "\u{F499}";
    pub const HEADPHONES: &str = "\u{F413}";
    pub const SPEAKER: &str = "\u{F57E}";
    pub const LAMP: &str = "\u{F454}";
    pub const PC: &str = "\u{F6A8}";
    pub const DISPLAY: &str = "\u{F302}";
    pub const HDD: &str = "\u{F411}";
    pub const JOYSTICK: &str = "\u{F448}";
    pub const GRID: &str = "\u{F3FA}";
    pub const STACK: &str = "\u{F585}";
}

// ------------------------------------------------------------------ fonts
fn windows_font(name: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    std::fs::read(dir.join("Fonts").join(name)).ok()
}

/// Segoe UI (regular, semibold, bold), Consolas, Segoe UI Symbol and Bootstrap Icons. System fonts are read from
/// %WINDIR%\Fonts so the binary does not carry them; egui's bundled fonts stay as the last fallback (emoji).
pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let fallback = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mono_fallback = defs.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    defs.font_data.insert("icons".into(), Arc::new(FontData::from_static(ICON_FONT).tweak(FontTweak { y_offset_factor: 0.1, ..Default::default() })));
    let mut load = |key: &str, file: &str| -> Option<String> {
        let bytes = windows_font(file)?;
        defs.font_data.insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
        Some(key.to_owned())
    };
    let regular = load("ui", "segoeui.ttf");
    let semi = load("ui-semi", "seguisb.ttf").or_else(|| regular.clone());
    let bold = load("ui-bold", "segoeuib.ttf").or_else(|| semi.clone());
    let mono = load("mono", "consola.ttf");
    let symbol = load("symbol", "seguisym.ttf");
    let chain = |first: Option<String>, rest: &[String]| -> Vec<String> {
        first.into_iter().chain(Some("icons".to_owned())).chain(symbol.clone()).chain(rest.iter().cloned()).collect()
    };
    let fams = &mut defs.families;
    fams.insert(FontFamily::Name("semi".into()), chain(semi, &fallback));
    fams.insert(FontFamily::Name("bold".into()), chain(bold, &fallback));
    fams.insert(FontFamily::Monospace, chain(mono, &mono_fallback));
    fams.insert(FontFamily::Proportional, chain(regular, &fallback));
    ctx.set_fonts(defs);
}

pub fn font(size: f32) -> FontId { FontId::proportional(size) }
pub fn semi(size: f32) -> FontId { FontId::new(size, FontFamily::Name("semi".into())) }
pub fn bold(size: f32) -> FontId { FontId::new(size, FontFamily::Name("bold".into())) }
pub fn mono(size: f32) -> FontId { FontId::monospace(size) }

/// egui's own widgets (scroll bars, combo boxes, text fields, menus) in the app's colours.
pub fn apply_style(ctx: &egui::Context) {
    let a = accent();
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.combo_height = 320.0;
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.floating = true;
        s.interaction.tooltip_delay = 0.35;
        s.text_styles.insert(egui::TextStyle::Body, font(13.0));
        s.text_styles.insert(egui::TextStyle::Button, font(13.0));
        s.text_styles.insert(egui::TextStyle::Small, font(11.0));
        s.text_styles.insert(egui::TextStyle::Monospace, mono(12.0));
        s.text_styles.insert(egui::TextStyle::Heading, bold(22.0));
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE2);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = INPUT;
        v.faint_bg_color = PANEL2;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = a;
        v.selection.bg_fill = alpha(a, 0.45);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.text_cursor.stroke = Stroke::new(2.0, a);
        v.popup_shadow = egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(140) };
        v.window_shadow = egui::epaint::Shadow { offset: [0, 16], blur: 48, spread: 0, color: Color32::from_black_alpha(160) };
        let w = &mut v.widgets;
        let r = CornerRadius::same(8);
        w.noninteractive.bg_fill = PANEL;
        w.noninteractive.weak_bg_fill = PANEL;
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT2);
        w.noninteractive.corner_radius = r;
        w.inactive.bg_fill = INPUT;
        w.inactive.weak_bg_fill = INPUT;
        w.inactive.bg_stroke = Stroke::new(1.0, LINE2);
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.corner_radius = r;
        w.hovered.bg_fill = HOVER;
        w.hovered.weak_bg_fill = HOVER;
        w.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x41, 0x4a, 0x68));
        w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        w.hovered.corner_radius = r;
        w.hovered.expansion = 0.0;
        w.active.bg_fill = PANEL2;
        w.active.weak_bg_fill = PANEL2;
        w.active.bg_stroke = Stroke::new(1.0, a);
        w.active.fg_stroke = Stroke::new(1.0, TEXT);
        w.active.corner_radius = r;
        w.active.expansion = 0.0;
        w.open.bg_fill = PANEL2;
        w.open.weak_bg_fill = PANEL2;
        w.open.bg_stroke = Stroke::new(1.0, a);
        w.open.fg_stroke = Stroke::new(1.0, TEXT);
        w.open.corner_radius = r;
    });
}

// ------------------------------------------------------------------ layout helpers
/// A rounded panel (`.panel`): #141724 with a #242a3d outline.
pub fn panel_frame() -> Frame { Frame::new().fill(PANEL).stroke(Stroke::new(1.0, LINE)).corner_radius(12).inner_margin(Margin::same(16)) }
pub fn card_frame(fill: Color32, stroke: Color32, pad: i8) -> Frame { Frame::new().fill(fill).stroke(Stroke::new(1.0, stroke)).corner_radius(12).inner_margin(Margin::same(pad)) }

/// Small uppercase section heading (`h3`).
pub fn h3(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(spaced(&text.to_uppercase())).font(bold(11.5)).color(TEXT2))
}
fn spaced(s: &str) -> String { s.to_string() }
/// Page heading and description (`.view-head`).
pub fn h2(ui: &mut Ui, title: &str, sub: &str) {
    ui.label(RichText::new(title).font(bold(22.0)).color(TEXT));
    if !sub.is_empty() { ui.label(RichText::new(sub).font(font(13.0)).color(TEXT2)); }
}
pub fn muted(ui: &mut Ui, text: &str) -> Response { ui.add(egui::Label::new(RichText::new(text).font(font(12.0)).color(TEXT3)).wrap()) }
pub fn text2(ui: &mut Ui, text: &str) -> Response { ui.label(RichText::new(text).font(font(13.0)).color(TEXT2)) }
pub fn strong(ui: &mut Ui, text: &str, size: f32) -> Response { ui.label(RichText::new(text).font(semi(size)).color(TEXT)) }

// ------------------------------------------------------------------ buttons
#[derive(Clone, Copy, PartialEq)]
pub enum Btn { Primary, Ghost, Danger }

fn btn_size(ui: &Ui, text: &str, f: &FontId, small: bool) -> Vec2 {
    let w = ui.fonts_mut(|fo| fo.layout_no_wrap(text.to_owned(), f.clone(), TEXT).size().x);
    if small { vec2(w + 20.0, 26.0) } else { vec2(w + 28.0, 34.0) }
}

/// `.primary` / `.ghost` / `.danger` buttons.
pub fn button(ui: &mut Ui, text: &str, kind: Btn, small: bool) -> Response { button_en(ui, text, kind, small, true) }
pub fn button_en(ui: &mut Ui, text: &str, kind: Btn, small: bool, enabled: bool) -> Response {
    let f = semi(if small { 12.0 } else { 13.0 });
    let size = btn_size(ui, text, &f, small);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hov = enabled && resp.hovered();
    let p = ui.painter();
    let r = CornerRadius::same(if small { 7 } else { 9 });
    let a = accent();
    let fg = match kind {
        Btn::Primary => {
            gradient_rect(p, rect, r, if hov { mix(a, Color32::WHITE, 0.12) } else { a }, if hov { mix(accent_deep(), Color32::WHITE, 0.08) } else { accent_deep() }, true);
            on_accent()
        }
        Btn::Ghost => { p.rect(rect, r, if hov { HOVER } else { PANEL2 }, Stroke::new(1.0, if hov { Color32::from_rgb(0x41, 0x4a, 0x68) } else { LINE2 }), StrokeKind::Inside); TEXT }
        Btn::Danger => { p.rect(rect, r, alpha(BAD, if hov { 0.2 } else { 0.1 }), Stroke::new(1.0, alpha(BAD, 0.35)), StrokeKind::Inside); Color32::from_rgb(0xff, 0x80, 0x98) }
    };
    p.text(rect.center(), Align2::CENTER_CENTER, text, f, if enabled { fg } else { alpha(fg, 0.4) });
    if hov { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
    resp
}

/// Square icon button (`.icon-btn`).
pub fn icon_button(ui: &mut Ui, glyph: &str, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hov = resp.hovered();
    if hov { ui.painter().rect_filled(rect, 8, PANEL2); ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, font(15.0), if hov { TEXT } else { TEXT2 });
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}

/// Blends two colours including their opacity.
pub fn lerp_c(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Outline points of a rounded rectangle, clockwise from the top-left corner.
fn rounded_outline(rect: Rect, r: CornerRadius) -> Vec<Pos2> {
    let mut pts = vec![];
    let max = rect.width().min(rect.height()) / 2.0;
    for (rad, c, start) in [
        (r.nw as f32, pos2(rect.left(), rect.top()), 180.0f32),
        (r.ne as f32, pos2(rect.right(), rect.top()), 270.0),
        (r.se as f32, pos2(rect.right(), rect.bottom()), 0.0),
        (r.sw as f32, pos2(rect.left(), rect.bottom()), 90.0),
    ] {
        let rad = rad.min(max);
        if rad < 0.5 { pts.push(c); continue; }
        let center = pos2(if c.x == rect.left() { c.x + rad } else { c.x - rad }, if c.y == rect.top() { c.y + rad } else { c.y - rad });
        let seg = ((rad / 2.0).ceil() as usize).clamp(3, 10);
        for i in 0..=seg {
            let a = (start + 90.0 * i as f32 / seg as f32).to_radians();
            pts.push(center + vec2(a.cos(), a.sin()) * rad);
        }
    }
    pts
}

/// A painted rect (rounded or not) with a smooth two-colour gradient, left to right or diagonal.
/// Drawn as one mesh, so it has no bands and translucent colours blend evenly.
pub fn gradient_rect(p: &egui::Painter, rect: Rect, r: CornerRadius, a: Color32, b: Color32, diagonal: bool) {
    let t = |q: Pos2| {
        let x = (q.x - rect.left()) / rect.width().max(1.0);
        if diagonal { (x + (q.y - rect.top()) / rect.height().max(1.0)) / 2.0 } else { x }
    };
    let pts = rounded_outline(rect, r);
    let mut m = Mesh::default();
    m.colored_vertex(rect.center(), lerp_c(a, b, 0.5));
    for q in &pts { m.colored_vertex(*q, lerp_c(a, b, t(*q))); }
    let n = pts.len() as u32;
    for i in 0..n { m.add_triangle(0, 1 + i, 1 + (i + 1) % n); }
    p.add(Shape::mesh(m));
}

/// A horizontal multi-stop gradient (the rainbow line, swatches of several colours).
pub fn stops_rect(p: &egui::Painter, rect: Rect, cols: &[Color32]) {
    if cols.is_empty() { return; }
    if cols.len() == 1 { p.rect_filled(rect, 0, cols[0]); return; }
    let mut m = Mesh::default();
    let n = cols.len() - 1;
    for (i, c) in cols.iter().enumerate() {
        let x = rect.left() + rect.width() * i as f32 / n as f32;
        m.colored_vertex(pos2(x, rect.top()), *c);
        m.colored_vertex(pos2(x, rect.bottom()), *c);
    }
    for i in 0..n as u32 { let b = i * 2; m.add_triangle(b, b + 1, b + 2); m.add_triangle(b + 1, b + 3, b + 2); }
    p.add(Shape::mesh(m));
}

/// Rounded multi-stop swatch: paints the gradient then masks the corners with the background.
pub fn swatch_grad(p: &egui::Painter, rect: Rect, cols: &[Color32], radius: f32, bg: Color32) {
    stops_rect(p, rect, cols);
    rounded_mask(p, rect, radius, bg);
}
/// Covers the corners of `rect` outside a rounded rectangle with `bg`.
pub fn rounded_mask(p: &egui::Painter, rect: Rect, r: f32, bg: Color32) {
    let seg = 6;
    for (corner, start) in [(rect.left_top(), 180.0f32), (rect.right_top(), 270.0), (rect.right_bottom(), 0.0), (rect.left_bottom(), 90.0)] {
        let center = pos2(
            if corner.x == rect.left() { rect.left() + r } else { rect.right() - r },
            if corner.y == rect.top() { rect.top() + r } else { rect.bottom() - r },
        );
        let mut pts = vec![corner];
        for i in 0..=seg {
            let a = (start + 90.0 * i as f32 / seg as f32).to_radians();
            pts.push(center + vec2(a.cos(), a.sin()) * r);
        }
        p.add(Shape::convex_polygon(pts, bg, Stroke::NONE));
    }
}

// ------------------------------------------------------------------ inputs
/// `.switch` toggle. Returns true when it was flipped.
pub fn switch(ui: &mut Ui, on: &mut bool, small: bool) -> bool {
    let size = if small { vec2(30.0, 17.0) } else { vec2(36.0, 20.0) };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() { *on = !*on; }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let p = ui.painter();
    p.rect_filled(rect, rect.height() / 2.0, mix(TRACK, accent(), t));
    let d = rect.height() - 6.0;
    let x = egui::lerp((rect.left() + 3.0 + d / 2.0)..=(rect.right() - 3.0 - d / 2.0), t);
    p.circle_filled(pos2(x, rect.center().y), d / 2.0, mix(Color32::from_rgb(0x8d, 0x94, 0xad), on_accent(), t));
    if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
    resp.clicked()
}
/// A switch with a label after it (`.switch em`).
pub fn switch_label(ui: &mut Ui, on: &mut bool, label: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed = switch(ui, on, false);
        let r = ui.add(egui::Label::new(RichText::new(label).font(font(12.5)).color(TEXT2)).sense(Sense::click()));
        if r.clicked() { *on = !*on; changed = true; }
    });
    changed
}

/// `.seg` segmented control. `accent_on` paints the chosen segment in the accent colour.
pub fn seg<T: PartialEq + Clone>(ui: &mut Ui, cur: &T, opts: &[(T, &str)], accent_on: bool) -> Option<T> { seg_en(ui, cur, opts, accent_on, &[]) }
pub fn seg_en<T: PartialEq + Clone>(ui: &mut Ui, cur: &T, opts: &[(T, &str)], accent_on: bool, disabled: &[usize]) -> Option<T> {
    let f = semi(12.0);
    let widths: Vec<f32> = opts.iter().map(|(_, l)| ui.fonts_mut(|fo| fo.layout_no_wrap(l.to_string(), f.clone(), TEXT).size().x) + 24.0).collect();
    let total = widths.iter().sum::<f32>() + 6.0 + 2.0 * (opts.len().saturating_sub(1)) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 32.0), Sense::hover());
    ui.painter().rect(rect, 9, INPUT, Stroke::new(1.0, LINE2), StrokeKind::Inside);
    let mut x = rect.left() + 3.0;
    let mut out = None;
    for (i, ((v, l), w)) in opts.iter().zip(&widths).enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(*w, rect.height() - 6.0));
        let en = !disabled.contains(&i);
        let resp = ui.interact(r, ui.scope_id().with(("seg", rect.min.x as i32, rect.min.y as i32, i)), if en { Sense::click() } else { Sense::hover() });
        let on = v == cur;
        let p = ui.painter();
        let fg = if on && accent_on { p.rect_filled(r, 6, accent()); on_accent() }
            else if on { p.rect(r, 6, PANEL2, Stroke::new(1.0, LINE2), StrokeKind::Inside); TEXT }
            else if en && resp.hovered() { TEXT } else { TEXT2 };
        p.text(r.center(), Align2::CENTER_CENTER, l, f.clone(), if en { fg } else { alpha(fg, 0.35) });
        if en && resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
        if en && resp.clicked() && !on { out = Some(v.clone()); }
        x += w + 2.0;
    }
    out
}

/// `input[type=range]`: a 6 px track filled with `color` up to the value and a white thumb with a coloured ring.
/// Returns the response (changed while dragging).
pub fn slider(ui: &mut Ui, v: &mut f64, min: f64, max: f64, step: f64, width: f32, color: Color32) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 16.0, 6.0));
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on() {
            let t = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
            let mut nv = min + t * (max - min);
            if step > 0.0 { nv = (nv / step).round() * step; }
            nv = nv.clamp(min.min(max), max.max(min));
            if (nv - *v).abs() > f64::EPSILON { *v = nv; resp.mark_changed(); }
        }
    }
    if resp.hovered() {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy != 0.0 {
            let st = if step > 0.0 { step } else { (max - min) / 100.0 };
            let nv = (*v + st * dy.signum() as f64).clamp(min, max);
            if nv != *v { *v = nv; resp.mark_changed(); }
        }
    }
    let t = if max > min { ((*v - min) / (max - min)).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let p = ui.painter();
    p.rect_filled(track, 3, TRACK);
    let fill = Rect::from_min_max(track.min, pos2(track.left() + track.width() * t, track.bottom()));
    p.rect_filled(fill, 3, color);
    let c = pos2(track.left() + track.width() * t, track.center().y);
    let active = resp.dragged();
    p.circle_filled(c, if active { 12.0 } else { 11.0 }, alpha(color, 0.18));
    p.circle_filled(c, if active { 9.2 } else { 8.0 }, color);
    p.circle_filled(c, if active { 6.0 } else { 5.0 }, Color32::WHITE);
    if resp.hovered() || active { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
    resp
}

/// A select box (`select.input`). Returns the picked value when it changes.
pub fn select<T: PartialEq + Clone>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, cur: &T, opts: &[(T, String)], width: f32) -> Option<T> {
    let label = opts.iter().find(|(v, _)| v == cur).map(|(_, l)| l.clone()).unwrap_or_default();
    let mut out = None;
    egui::ComboBox::from_id_salt(id).selected_text(RichText::new(label).color(TEXT)).width(width).show_ui(ui, |ui| {
        ui.set_min_width(width);
        for (v, l) in opts {
            if ui.selectable_label(v == cur, l).clicked() && v != cur { out = Some(v.clone()); }
        }
    });
    out
}
pub fn select_str(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, cur: &str, opts: &[(&str, &str)], width: f32) -> Option<String> {
    let o: Vec<(String, String)> = opts.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect();
    select(ui, id, &cur.to_string(), &o, width)
}

/// Single-line text field. Returns the response.
pub fn text_input(ui: &mut Ui, s: &mut String, width: f32, hint: &str) -> Response {
    ui.add(egui::TextEdit::singleline(s).desired_width(width).hint_text(RichText::new(hint).color(TEXT3)).margin(Margin::symmetric(9, 6)))
}

/// A badge (`.badge`).
pub fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    let f = semi(10.5);
    let w = ui.fonts_mut(|fo| fo.layout_no_wrap(text.to_owned(), f.clone(), fg).size().x);
    let (rect, resp) = ui.allocate_exact_size(vec2(w + 16.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, 10, bg);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, f, fg);
    resp
}
pub fn badge_rect(p: &egui::Painter, pos: Pos2, anchor: Align2, text: &str, fg: Color32, bg: Color32, size: f32) -> Rect {
    let galley = p.layout_no_wrap(text.to_owned(), semi(size), fg);
    let r = anchor.anchor_size(pos, galley.size() + vec2(14.0, 5.0));
    p.rect_filled(r, r.height() / 2.0, bg);
    p.galley(r.center() - galley.size() / 2.0, galley, fg);
    r
}

/// `<kbd>` keys for an accelerator such as "CommandOrControl+Alt+L".
pub fn kbd_text(acc: &str) -> String {
    acc.split('+').map(|p| match p { "CommandOrControl" => "Ctrl", "Super" => "Win", "Up" => "↑", "Down" => "↓", "Left" => "←", "Right" => "→", o => o }).collect::<Vec<_>>().join(" + ")
}
pub fn kbd(ui: &mut Ui, key: &str) {
    let f = mono(11.0);
    let w = ui.fonts_mut(|fo| fo.layout_no_wrap(key.to_owned(), f.clone(), TEXT).size().x);
    let (rect, _) = ui.allocate_exact_size(vec2(w + 11.0, 19.0), Sense::hover());
    let p = ui.painter();
    p.rect(rect, 4, PANEL2, Stroke::new(1.0, LINE2), StrokeKind::Inside);
    p.line_segment([rect.left_bottom() + vec2(3.0, -0.5), rect.right_bottom() + vec2(-3.0, -0.5)], Stroke::new(1.0, LINE2));
    p.text(rect.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, key, f, TEXT);
}
pub fn kbd_row(ui: &mut Ui, acc: &str) {
    ui.spacing_mut().item_spacing.x = 3.0;
    let text = kbd_text(acc);
    for (i, k) in text.split(" + ").enumerate() {
        if i > 0 { ui.label(RichText::new("+").font(font(11.0)).color(TEXT3)); }
        kbd(ui, k);
    }
}

/// A colour swatch (`.swatch`): rounded square with a soft outline. Returns its response.
pub fn swatch(ui: &mut Ui, c: Color32, size: f32, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = ui.painter();
    if selected { p.rect_stroke(rect.expand(3.0), 11, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside); }
    p.rect(rect, 9, c, Stroke::new(1.0, Color32::from_white_alpha(38)), StrokeKind::Inside);
    if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
    resp
}

/// The status dot used by Gaming mode / Schedule (`.gm-status i`), pulsing while live.
pub fn status_dot(ui: &mut Ui, live: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    let p = ui.painter();
    if live {
        let t = ui.input(|i| i.time) as f32;
        let a = 0.35 + 0.65 * (0.5 + 0.5 * (t * std::f32::consts::TAU / 1.6).cos());
        p.circle_filled(rect.center(), 8.0, alpha(OK, 0.15 * a));
        p.circle_filled(rect.center(), 4.0, alpha(OK, a));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    } else {
        p.circle_filled(rect.center(), 4.0, Color32::from_rgb(0x3a, 0x41, 0x60));
    }
}

/// Paints a strip preview of LED colours (gallery tiles, profile cards): bands with a light-to-dark sheen.
pub fn led_strip(p: &egui::Painter, rect: Rect, cols: &[[f32; 3]], scale: f32) {
    p.rect_filled(rect, 0, Color32::from_rgb(7, 8, 13));
    if cols.is_empty() { return; }
    let n = cols.len();
    let w = rect.width() / n as f32;
    let mut m = Mesh::default();
    for (i, c) in cols.iter().enumerate() {
        let col = rgbf([c[0] * scale, c[1] * scale, c[2] * scale]);
        let r = Rect::from_min_size(pos2(rect.left() + i as f32 * w, rect.top()), vec2(w + 0.6, rect.height()));
        let b = m.vertices.len() as u32;
        m.colored_vertex(r.left_top(), col); m.colored_vertex(r.right_top(), col); m.colored_vertex(r.right_bottom(), col); m.colored_vertex(r.left_bottom(), col);
        m.add_triangle(b, b + 1, b + 2); m.add_triangle(b, b + 2, b + 3);
    }
    // Sheen: white at the top, clear in the middle, dark at the bottom.
    let top = Color32::from_white_alpha(20);
    let mid = Color32::TRANSPARENT;
    let bot = Color32::from_black_alpha(115);
    let hy = rect.center().y;
    let b = m.vertices.len() as u32;
    m.colored_vertex(rect.left_top(), top); m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(pos2(rect.right(), hy), mid); m.colored_vertex(pos2(rect.left(), hy), mid);
    m.colored_vertex(rect.right_bottom(), bot); m.colored_vertex(rect.left_bottom(), bot);
    m.add_triangle(b, b + 1, b + 2); m.add_triangle(b, b + 2, b + 3);
    m.add_triangle(b + 3, b + 2, b + 4); m.add_triangle(b + 3, b + 4, b + 5);
    p.add(Shape::mesh(m));
}

/// Draws a soft radial-ish glow (stack of translucent ellipses) — used for the device card glow.
pub fn glow(p: &egui::Painter, center: Pos2, radius: Vec2, c: Color32, strength: f32) {
    // One radial mesh that fades smoothly to nothing at the edge (no visible rings).
    const SEG: usize = 48;
    const RINGS: usize = 6;
    let mut m = Mesh::default();
    m.colored_vertex(center, alpha(c, strength));
    for k in 1..=RINGS {
        let f = k as f32 / RINGS as f32;
        let a = strength * (1.0 - f) * (1.0 - f);
        for i in 0..SEG {
            let ang = i as f32 / SEG as f32 * std::f32::consts::TAU;
            m.colored_vertex(center + vec2(ang.cos() * radius.x, ang.sin() * radius.y) * f, alpha(c, a));
        }
    }
    let s = SEG as u32;
    for i in 0..s { m.add_triangle(0, 1 + i, 1 + (i + 1) % s); }
    for k in 0..(RINGS as u32 - 1) {
        let (o, n) = (1 + k * s, 1 + (k + 1) * s);
        for i in 0..s { let j = (i + 1) % s; m.add_triangle(o + i, n + i, n + j); m.add_triangle(o + i, n + j, o + j); }
    }
    p.add(Shape::mesh(m));
}

/// Colour for a battery level: red at 15 % and under, amber up to 40 %, green above; the accent while charging.
pub fn battery_color(pct: u64, charging: bool) -> Color32 { if charging { accent() } else if pct <= 15 { BAD } else if pct <= 40 { WARN } else { OK } }

/// A small battery drawn with its fill level, and the percentage after it, right-aligned to `right` on `y`.
/// Returns the width used.
pub fn paint_battery(p: &egui::Painter, right: f32, y: f32, pct: u64, charging: bool, size: f32) -> f32 {
    let c = battery_color(pct, charging);
    let txt = format!("{pct}%");
    let g = p.layout_no_wrap(txt, semi(size), c);
    let tw = g.size().x;
    p.galley(egui::pos2(right - tw, y - g.size().y / 2.0), g, c);
    let (bw, bh) = (size * 1.55, size * 0.8);
    let body = egui::Rect::from_min_size(egui::pos2(right - tw - 6.0 - bw - 2.0, y - bh / 2.0), egui::vec2(bw, bh));
    p.rect_stroke(body, 2.0, egui::Stroke::new(1.2, c), egui::StrokeKind::Inside);
    p.rect_filled(egui::Rect::from_min_size(egui::pos2(body.right(), y - bh * 0.22), egui::vec2(2.0, bh * 0.44)), 1.0, c);
    let inner = body.shrink(2.4);
    p.rect_filled(egui::Rect::from_min_size(inner.min, egui::vec2(inner.width() * (pct.min(100) as f32 / 100.0).max(0.08), inner.height())), 1.0, c);
    if charging {
        // a small bolt over the body
        let m = body.center();
        let s = bh * 0.42;
        p.add(egui::Shape::convex_polygon(vec![egui::pos2(m.x + s * 0.2, m.y - s), egui::pos2(m.x - s * 0.55, m.y + s * 0.15), egui::pos2(m.x - s * 0.05, m.y + s * 0.15), egui::pos2(m.x - s * 0.2, m.y + s), egui::pos2(m.x + s * 0.55, m.y - s * 0.15), egui::pos2(m.x + s * 0.05, m.y - s * 0.15)], DEEP, egui::Stroke::NONE));
    }
    tw + 6.0 + bw + 2.0
}
