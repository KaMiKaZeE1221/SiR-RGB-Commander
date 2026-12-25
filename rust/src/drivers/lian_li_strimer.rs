//! Lian Li Strimer L Connect (USB HID 0CF2:A200, interface 1, usage page FF72). From OpenRGB's LianLiStrimerLConnectController:
//! 255-byte reports with id E0. Mode E0 1<zone> <mode> <speed> <direction> <brightness> (mode 01 = direct);
//! colours E0 3<zone> then R B G per LED; apply E0 2C 0F FF. Zones 0-5 are the 24-pin strips (20 LEDs),
//! zones 6-11 the 8-pin GPU strips (27 LEDs).
use super::{hid_find, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

struct Strimer { dev: HidDevice, info: Info, last: Option<Vec<Rgb>> }

impl Device for Strimer {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) {
        for z in 0..12u8 { hid_write(&self.dev, &[0xE0, 0x10 | z, 0x01, 0x00, 0x00, 0x00], 255); }
        self.last = None;
    }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let mut k = 0;
        for (z, zone) in self.info.zones.iter().enumerate() {
            let mut p = vec![0xE0, 0x30 | z as u8];
            for c in &colors[k.min(colors.len())..(k + zone.leds).min(colors.len())] { p.extend([c[0], c[2], c[1]]); }
            k += zone.leds;
            hid_write(&self.dev, &p, 255);
        }
        hid_write(&self.dev, &[0xE0, 0x2C, 0x0F, 0xFF], 255);
        self.last = Some(colors.to_vec());
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    hid_find(ctx, 0x0CF2, &[0xA200], Some(1), Some(0xFF72)).into_iter().map(|d| match ctx.hid.open_path(d.path()) {
        Ok(dev) => {
            let mut zones: Vec<Zone> = (0..6).map(|i| Zone::fixed(&format!("24 Pin ATX Strip {}", i + 1), 1, 20)).collect();
            zones.extend((0..6).map(|i| Zone::fixed(&format!("8 Pin GPU Strip {}", i + 1), 1, 27)));
            Detected::Ok(Box::new(Strimer { dev, last: None, info: Info {
                name: "Lian Li Strimer L Connect".into(), vendor: "Lian Li".into(), kind: "LED Strip".into(), description: "Lian Li Strimer L Connect cable controller".into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
                zones, modes: vec![Mode::direct(-1)], min_frame_ms: 50, ..Default::default()
            } }))
        }
        Err(e) => Detected::Err(format!("Lian Li Strimer L Connect: {e} (close L-Connect first)")),
    }).collect()
}
