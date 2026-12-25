//! Lian Li Galahad II Trinity / Trinity Performance AIO (USB HID 0416:7373 / 7371, interface 2). From OpenRGB's
//! LianLiGAIITrinityController: 64-byte reports with id 01; RGB control 01 83 00 00 00 13 <ring> <mode> <brightness>
//! <speed> then R G B for the inner and outer ring. Static colour (mode 03, both rings 02) is used for direct colours.
use super::{hid_find, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

struct Ga2 { dev: HidDevice, info: Info, last: Option<Vec<Rgb>> }

impl Device for Ga2 {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, c: &[Rgb]) {
        if self.last.as_deref() == Some(c) || c.len() < 2 { return; }
        let (a, b) = (c[0], c[1]);
        hid_write(&self.dev, &[0x01, 0x83, 0, 0, 0, 0x13, 0x02, 0x03, 0x04, 0x00, a[0], a[1], a[2], b[0], b[1], b[2]], 64);
        self.last = Some(c.to_vec());
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    hid_find(ctx, 0x0416, &[0x7373, 0x7371], Some(2), None).into_iter().map(|d| {
        let name = if d.product_id() == 0x7371 { "Lian Li Galahad II Trinity Performance" } else { "Lian Li Galahad II Trinity" };
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => Detected::Ok(Box::new(Ga2 { dev, last: None, info: Info {
                name: name.into(), vendor: "Lian Li".into(), kind: "Cooler".into(), description: "Lian Li Galahad II Trinity AIO pump".into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                zones: vec![Zone::fixed("Inner ring", 0, 1), Zone::fixed("Outer ring", 0, 1)], modes: vec![Mode::direct(-1)], min_frame_ms: 50, ..Default::default()
            } })),
            Err(e) => Detected::Err(format!("{name}: {e} (close L-Connect first)")),
        }
    }).collect()
}
