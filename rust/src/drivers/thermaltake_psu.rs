//! Thermaltake Toughpower iRGB PLUS / DPS G digital PSUs (USB 264A:2329, the PSU's mini-USB link).
//! The fan ring's 12 addressable LEDs: OUT 30 42 18 + 12 x (G, R, B), IN 30 42 fc (ack).
//! Layout and G,R,B order were confirmed LED by LED on an iRGB PLUS 1050W.

use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const VID: u16 = 0x264A;
const PIDS: &[u16] = &[0x2329];
const LEDS: usize = 12;
const MODELS: &[(&str, &str)] = &[("TPI-1050F2FDP", "Toughpower iRGB PLUS 1050W Platinum")];

struct Psu { dev: HidDevice, info: Info, last: Option<Vec<Rgb>> }

impl Device for Psu {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        let c: Vec<Rgb> = (0..LEDS).map(|i| colors.get(i).copied().unwrap_or([0, 0, 0])).collect();
        if self.last.as_ref() == Some(&c) { return; }
        let mut b = vec![0x00, 0x30, 0x42, 0x18];
        for x in &c { b.extend_from_slice(&[x[1], x[0], x[2]]); }
        // Fire and forget: drop old replies first instead of blocking on the ack. The same link carries the PSU's
        // sensor readings for monitoring apps, so frames are only sent when the colours change.
        while !hid_read(&self.dev, 0).is_empty() {}
        hid_write(&self.dev, &b, 65);
        self.last = Some(c);
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for d in ctx.hid.device_list() {
        if d.vendor_id() != VID || !PIDS.contains(&d.product_id()) || d.usage_page() != 0xFF00 { continue; }
        let r = (|| -> Result<Psu, String> {
            let dev = ctx.hid.open_path(d.path()).map_err(|e| e.to_string())?;
            // Another app may be polling the PSU's telemetry on the same link: skip replies that aren't ours, and ask
            // again (up to 3 times) if the PSU was busy answering that app.
            let mut r = vec![];
            'ask: for _ in 0..3 {
                while !hid_read(&dev, 0).is_empty() {}
                hid_write(&dev, &[0x00, 0xFE, 0x31], 65);
                for _ in 0..6 {
                    r = hid_read(&dev, 250);
                    if r.len() >= 2 && r[0] == 0xFE && r[1] == 0x31 { break 'ask; }
                }
            }
            if r.len() < 2 || r[0] != 0xFE || r[1] != 0x31 { return Err("PSU did not answer the model request".into()); }
            let model: String = r[2..].iter().take_while(|b| **b != 0).map(|b| *b as char).collect::<String>().trim().to_string();
            let nice = MODELS.iter().find(|m| m.0 == model).map(|m| m.1.to_string()).unwrap_or_else(|| if model.is_empty() { "Toughpower PSU".into() } else { model.clone() });
            Ok(Psu {
                dev, last: None,
                info: Info {
                    name: format!("Thermaltake {nice}"), vendor: "Thermaltake".into(), kind: "Power supply".into(), description: "Thermaltake digital PSU (fan LEDs)".into(),
                    version: model, location: format!("HID: {}", path_of(d)), zones: vec![Zone::fixed("PSU Fan", 1, LEDS)], modes: vec![Mode::direct(0x18)],
                    min_frame_ms: 100, ..Default::default()
                },
            })
        })();
        out.push(match r { Ok(p) => Detected::Ok(Box::new(p)), Err(e) => Detected::Err(format!("Thermaltake PSU: {e}")) });
    }
    out
}
