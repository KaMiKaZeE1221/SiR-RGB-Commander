//! Cooler Master RGB LED controller (USB 2516:004F, interface 1), four 12 V RGB ports.
//! Protocol as documented by OpenRGB's CMRGBController (untested here); every report is answered.
//! Colours ("Custom" / multiple mode): 41 80 · 51 30 · 51 A8 00 00 <R G B × 4> · 51 28 00 00 04 · 51 30 ·
//! 51 2C 00 00 04 00 00 FF FF FF R1 G1 B1 00 00 00 FF… · 50 55 · 41 00.

use super::{hid_drain, hid_match, hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const VID: u16 = 0x2516;
const PID: u16 = 0x004F;
const MODE_MULTIPLE: u8 = 0x04;

struct CmRgb { dev: HidDevice, info: Info, last: Option<Vec<Rgb>> }

impl CmRgb {
    fn send(&self, bytes: &[u8]) {
        hid_drain(&self.dev, 8);
        hid_write(&self.dev, bytes, 65);
        hid_read(&self.dev, 250);
    }
}

/// The full mode configuration report (OpenRGB's SendSetConfig, not simplified).
fn config_report(mode: u8, speed: u8, brightness: u8, c1: Rgb, c2: Rgb) -> [u8; 65] {
    let mut b = [0u8; 65];
    b[1] = 0x51; b[2] = 0x2C; b[3] = 0x00; b[5] = mode; b[6] = speed;
    b[7] = if mode == 0x01 { 0x20 } else { 0x00 };
    b[8] = if mode == 0x03 { 0x19 } else { 0xFF };
    b[9] = 0xFF; b[10] = brightness;
    b[11..14].copy_from_slice(&c1);
    b[14..17].copy_from_slice(&c2);
    for x in b.iter_mut().skip(17) { *x = 0xFF; }
    b
}

impl Device for CmRgb {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        let c: Vec<Rgb> = (0..4).map(|i| colors.get(i).copied().unwrap_or([0, 0, 0])).collect();
        if self.last.as_ref() == Some(&c) { return; }
        self.send(&[0x00, 0x41, 0x80]);
        self.send(&[0x00, 0x51, 0x30]);
        let mut p = vec![0x00, 0x51, 0xA8, 0x00, 0x00];
        for x in &c { p.extend_from_slice(x); }
        self.send(&p);
        self.send(&[0x00, 0x51, 0x28, 0x00, 0x00, MODE_MULTIPLE]);
        self.send(&[0x00, 0x51, 0x30]);
        self.send(&config_report(MODE_MULTIPLE, 0x00, 0xFF, c[0], [0, 0, 0]));
        self.send(&[0x00, 0x50, 0x55]);
        self.send(&[0x00, 0x41, 0x00]);
        self.last = Some(c);
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let Some(d) = ctx.hid.device_list().find(|d| d.vendor_id() == VID && d.product_id() == PID && hid_match(d, 1, 0xFF00, 1)) else { return vec![] };
    let name = "Cooler Master RGB Controller";
    match ctx.hid.open_path(d.path()) {
        Ok(dev) => vec![Detected::Ok(Box::new(CmRgb {
            dev, last: None,
            info: Info {
                name: name.into(), vendor: "Cooler Master".into(), kind: "LED Controller".into(),
                description: "Cooler Master 4-port RGB controller (untested)".into(), location: format!("HID: {}", path_of(d)),
                serial: d.serial_number().unwrap_or("").into(), zones: vec![Zone::fixed("Controller", 1, 4)], modes: vec![Mode::direct(-1)],
                min_frame_ms: 250, slow_direct: true, ..Default::default()
            },
        }))],
        Err(e) => vec![Detected::Err(format!("{name}: {e}"))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multiple_mode_config() {
        let b = config_report(MODE_MULTIPLE, 0, 0xFF, [1, 2, 3], [0, 0, 0]);
        assert_eq!(&b[..17], &[0, 0x51, 0x2C, 0, 0, 4, 0, 0, 0xFF, 0xFF, 0xFF, 1, 2, 3, 0, 0, 0]);
        assert!(b[17..].iter().all(|x| *x == 0xFF));
    }
}
