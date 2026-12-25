//! NZXT Kraken X42/X52/X62/X72 and M22 (USB HID 1E71:170E / 1715). From OpenRGB's NZXTKrakenController:
//! 64-byte report 02 4C <channel> <mode> <speed> then 9 colours: the logo as G R B, then the 8 ring LEDs as R G B.
//! Channel 0 sets logo and ring together; mode 00 (fixed) shows the colours as sent.
use super::{hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

struct Kraken { dev: HidDevice, info: Info, last: Option<Vec<Rgb>> }

impl Device for Kraken {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, c: &[Rgb]) {
        if self.last.as_deref() == Some(c) || c.is_empty() { return; }
        let mut p = vec![0x02, 0x4C, 0x00, 0x00, 0x02, c[0][1], c[0][0], c[0][2]];
        for i in 1..9 { let x = c.get(i).copied().unwrap_or([0; 3]); p.extend(x); }
        hid_write(&self.dev, &p, 64);
        self.last = Some(c.to_vec());
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    super::hid_find(ctx, 0x1E71, &[0x170E, 0x1715], None, None).into_iter().map(|d| {
        let m2 = d.product_id() == 0x1715;
        let name = if m2 { "NZXT Kraken M2" } else { "NZXT Kraken X2" };
        match ctx.hid.open_path(d.path()) {
            Ok(dev) => Detected::Ok(Box::new(Kraken { dev, last: None, info: Info {
                name: name.into(), vendor: "NZXT".into(), kind: "Cooler".into(), description: "NZXT Kraken AIO pump (2nd generation)".into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                zones: if m2 { vec![Zone::fixed("Logo", 0, 1), Zone::fixed("Ring", 1, 8)] } else { vec![Zone::fixed("Logo", 0, 1), Zone::fixed("Ring", 1, 8)] },
                modes: vec![Mode::direct(-1)], min_frame_ms: 50, ..Default::default()
            } })),
            Err(e) => Detected::Err(format!("{name}: {e} (close NZXT CAM first)")),
        }
    }).collect()
}
