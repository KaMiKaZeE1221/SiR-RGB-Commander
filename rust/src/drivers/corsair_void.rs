//! Corsair Void Pro headsets (USB HID 1B1C:0A14 / 0A1A wireless, 0A17 / 0A1D USB), from OpenRGB's CorsairVoidController.
//! Lighting interface: usage page FFC5, usage 1.
//!   C8 01 00 hands the lighting to the host (sent again every second while we drive it), C8 00 00 gives it back.
//!   CB 06 then six register / value pairs: 1C R, 16 G, 17 B for the left earcup and 1D R, 18 G, 19 B for the right (20 bytes).
use super::{hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

const MODELS: &[(u16, &str)] = &[
    (0x0A14, "Corsair Void Pro Wireless"), (0x0A1A, "Corsair Void Pro Wireless"), (0x0A17, "Corsair Void Pro USB"), (0x0A1D, "Corsair Void Pro USB"),
];

struct Void { dev: HidDevice, info: Info, host: Option<Instant>, last: Option<Vec<Rgb>> }

impl Void {
    fn claim(&mut self) {
        if self.host.map(|t| t.elapsed() < Duration::from_millis(1000)).unwrap_or(false) { return; }
        hid_write(&self.dev, &[0xC8, 0x01, 0x00], 3);
        self.host = Some(Instant::now());
    }
    fn send(&mut self, colors: &[Rgb]) {
        self.claim();
        let l = colors.first().copied().unwrap_or([0, 0, 0]);
        let r = colors.get(1).copied().unwrap_or([0, 0, 0]);
        hid_write(&self.dev, &[0xCB, 0x06, 0x1C, l[0], 0x16, l[1], 0x17, l[2], 0x1D, r[0], 0x18, r[1], 0x19, r[2]], 20);
    }
}

impl Device for Void {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) && self.host.map(|t| t.elapsed() < Duration::from_millis(1000)).unwrap_or(false) { return; }
        self.send(colors);
        self.last = Some(colors.to_vec());
    }
    fn idle(&mut self) { if let Some(c) = self.last.clone() { self.send(&c); } }
    fn close(&mut self) { if self.host.is_some() { hid_write(&self.dev, &[0xC8, 0x00, 0x00], 3); } }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        if d.vendor_id() != 0x1B1C || d.usage_page() != 0xFFC5 || d.usage() != 0x01 { continue; }
        let Some(&(_, name)) = MODELS.iter().find(|m| m.0 == d.product_id()) else { continue };
        if !seen.insert(path_of(d)) { continue; }
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => out.push(Detected::Ok(Box::new(Void { dev, host: None, last: None, info: Info {
                name: name.into(), vendor: "Corsair".into(), kind: "Headset".into(), description: name.into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                zones: vec![Zone::fixed("Left Earcup", 0, 1), Zone::fixed("Right Earcup", 0, 1)],
                modes: vec![Mode::direct(-1)], min_frame_ms: 33, ..Default::default()
            } }))),
            Err(e) => out.push(Detected::Err(format!("{name}: {e} (close iCUE first)"))),
        }
    }
    out
}
