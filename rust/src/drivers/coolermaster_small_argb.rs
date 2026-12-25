//! Cooler Master Small ARGB controller (USB HID 2516:1000, interface 0, usage page FF00). From OpenRGB's
//! CMSmallARGBController: 65-byte reports. Direct mode: 80 10 01 00 02, then 80 0B 02 01 FE <speed> 10 FF.
//! Colours (R G B) go in packets whose second byte is the packet number (+80 on the last one): the first packet
//! carries 10 02 FF <count> and the colours from byte 6, later ones carry colours from byte 2. Up to 48 LEDs.
use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

struct Small { dev: HidDevice, info: Info, last: Option<Vec<Rgb>> }

impl Device for Small {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) {
        hid_write(&self.dev, &[0x00, 0x80, 0x10, 0x01, 0x00, 0x02], 65);
        hid_write(&self.dev, &[0x00, 0x80, 0x0B, 0x02, 0x01, 0xFE, 0x00, 0x10, 0xFF], 65);
        hid_read(&self.dev, 250);
        self.last = None;
    }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let n = self.info.zones[0].leds.min(colors.len());
        let data: Vec<u8> = colors[..n].iter().flat_map(|c| *c).collect();
        let (mut i, mut pkt) = (0usize, 0u8);
        loop {
            let mut b = vec![0u8; 65];
            let start = if pkt == 0 { b[2] = 0x10; b[3] = 0x02; b[4] = 0xFF; b[5] = n as u8; 6 } else { 2 };
            let take = (65 - start).min(data.len() - i);
            b[start..start + take].copy_from_slice(&data[i..i + take]);
            i += take;
            b[1] = pkt | if i >= data.len() { 0x80 } else { 0 };
            hid_write(&self.dev, &b, 65);
            pkt += 1;
            if i >= data.len() { break; }
        }
        self.last = Some(colors.to_vec());
    }
    fn resize_zone(&mut self, zone: usize, count: usize) -> bool {
        let Some(z) = self.info.zones.get_mut(zone) else { return false };
        z.leds = count.clamp(z.min, z.max);
        self.last = None;
        true
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    super::hid_find(ctx, 0x2516, &[0x1000], Some(0), Some(0xFF00)).into_iter().map(|d| match ctx.hid.open_path(d.path()) {
        Ok(dev) => Detected::Ok(Box::new(Small { dev, last: None, info: Info {
            name: "Cooler Master Small ARGB".into(), vendor: "Cooler Master".into(), kind: "LED Controller".into(), description: "Cooler Master Small ARGB controller".into(),
            location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
            zones: vec![Zone::sized("ARGB header", 0, 0, 48)], modes: vec![Mode::direct(-1)], min_frame_ms: 33, ..Default::default()
        } })),
        Err(e) => Detected::Err(format!("Cooler Master Small ARGB: {e} (close MasterPlus first)")),
    }).collect()
}
