//! Corsair iCUE LINK System Hub (USB HID 1B1C:0C3F, interface 0, usage page FF42). From OpenRGB's CorsairICueLinkController:
//! 513-byte reports 00 00 01 <command> <data>, each answered by a 512-byte reply.
//!   software mode 01 03 00 02 / hardware mode 01 03 00 01 · firmware 02 13
//!   endpoints: close 05 01 01 <ep>, open 0D 01 <ep> (0D 00 for colours), read 08 01, write 06 01 / 06 00 / 07 00
//!   device list: read endpoint 36 (reply type 21 00); colours: endpoint 22, type 12 00, R G B for every LED of every
//!   device in chain order, in chunks of 508 bytes. The hub falls back to its own lighting without data, so colours are
//!   re-sent every 5 s.
use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

// type, model, name, LEDs, internal
const DEVICES: &[(u8, u8, &str, usize, bool)] = &[
    (0x05, 0x02, "iCUE LINK 5000T RGB", 160, false),
    (0x05, 0x01, "iCUE LINK 9000D RGB AIRFLOW", 22, false),
    (0x05, 0x00, "iCUE LINK ADAPTER", 0, false),
    (0x06, 0x00, "iCUE LINK COOLER PUMP LCD", 24, false),
    (0x11, 0x00, "iCUE LINK TITAN 240", 20, false),
    (0x11, 0x04, "iCUE LINK TITAN 240", 20, false),
    (0x07, 0x00, "iCUE LINK H100i RGB", 20, false),
    (0x07, 0x04, "iCUE LINK H100i RGB", 20, false),
    (0x11, 0x01, "iCUE LINK TITAN 280", 20, false),
    (0x07, 0x01, "iCUE LINK H115i RGB", 20, false),
    (0x11, 0x02, "iCUE LINK TITAN 360", 20, false),
    (0x11, 0x05, "iCUE LINK TITAN 360", 20, false),
    (0x07, 0x02, "iCUE LINK H150i RGB", 20, false),
    (0x07, 0x05, "iCUE LINK H150i RGB", 20, false),
    (0x11, 0x03, "iCUE LINK TITAN 420", 20, false),
    (0x07, 0x03, "iCUE LINK H170i RGB", 20, false),
    (0x10, 0x00, "VRM COOLER MODULE", 0, false),
    (0x02, 0x00, "iCUE LINK LX RGB", 18, false),
    (0x14, 0x00, "ORIGIN OA", 0, false),
    (0x01, 0x00, "iCUE LINK QX RGB", 34, false),
    (0x13, 0x00, "iCUE LINK RX", 0, false),
    (0x04, 0x00, "iCUE LINK RX MAX", 0, false),
    (0x0F, 0x00, "iCUE LINK RX RGB", 8, false),
    (0x03, 0x00, "iCUE LINK RX RGB MAX", 8, false),
    (0x09, 0x00, "iCUE LINK XC7 ELITE", 24, false),
    (0x0C, 0x00, "iCUE LINK XD5 ELITE", 22, false),
    (0x0E, 0x00, "iCUE LINK XD5 ELITE LCD", 22, true),
    (0x19, 0x00, "iCUE LINK XD6 ELITE", 22, false),
    (0x0A, 0x00, "iCUE LINK XG3 HYBRID", 0, false),
    (0x0D, 0x00, "iCUE LINK XG7 RGB", 16, false),
];

struct Link { dev: HidDevice, info: Info, last: Option<Vec<Rgb>>, sent: Instant }

fn cmd(dev: &HidDevice, command: &[u8], data: &[u8], wait: Option<u8>) -> Vec<u8> {
    let mut b = vec![0u8, 0x00, 0x01];
    b.extend_from_slice(command);
    b.extend_from_slice(data);
    hid_write(dev, &b, 513);
    let mut r = hid_read(dev, 300);
    if let Some(t) = wait { for _ in 0..5 { if r.get(4) == Some(&t) { break; } r = hid_read(dev, 300); } }
    r
}

impl Link {
    fn send(&mut self, colors: &[Rgb]) {
        let data: Vec<u8> = colors.iter().flat_map(|c| *c).collect();
        let len = (data.len() + 2) as u16;
        let mut buf = vec![(len & 0xFF) as u8, (len >> 8) as u8, 0, 0, 0x12, 0x00];
        buf.extend(data);
        cmd(&self.dev, &[0x05, 0x01, 0x01], &[0x22], None);
        cmd(&self.dev, &[0x0D, 0x00], &[0x22], None);
        for (i, chunk) in buf.chunks(508).enumerate() { cmd(&self.dev, if i == 0 { &[0x06, 0x00] } else { &[0x07, 0x00] }, chunk, None); }
        cmd(&self.dev, &[0x05, 0x01, 0x01], &[0x22], None);
        self.sent = Instant::now();
    }
}

impl Device for Link {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.last = Some(colors.to_vec());
        self.send(colors);
    }
    fn idle(&mut self) { if self.sent.elapsed() > Duration::from_secs(5) { if let Some(l) = self.last.clone() { self.send(&l); } } }
    fn close(&mut self) { cmd(&self.dev, &[0x01, 0x03, 0x00, 0x01], &[], None); }
}

/// Devices on the hub's chain, in order: (name, LED count). LCD pump caps come right after their AIO.
fn chain(dev: &HidDevice) -> Vec<(String, usize, u8)> {
    cmd(dev, &[0x05, 0x01, 0x01], &[0x36], None);
    cmd(dev, &[0x0D, 0x01], &[0x36], None);
    let r = cmd(dev, &[0x08, 0x01], &[], Some(0x21));
    cmd(dev, &[0x05, 0x01, 0x01], &[0x36], None);
    let mut out = vec![];
    let Some(&count) = r.get(6) else { return out };
    let idx = r.get(7..).unwrap_or(&[]);
    let mut pos = 0;
    for _ in 0..count {
        if pos + 8 > idx.len() { break; }
        let id_len = idx[pos + 7] as usize;
        let (ty, model) = (idx[pos + 2], idx[pos + 3]);
        pos += 8 + id_len;
        if id_len == 0 { continue; }
        let Some(&(_, _, name, leds, internal)) = DEVICES.iter().find(|d| d.0 == ty && d.1 == model) else { continue };
        if internal || leds == 0 { continue; }
        out.push((name.to_string(), leds, ty));
    }
    // OpenRGB lists the pump cap (type 06) right after the AIO it belongs to.
    let caps: Vec<_> = out.iter().filter(|d| d.2 == 0x06).cloned().collect();
    let mut sorted = vec![];
    for d in out.into_iter().filter(|d| d.2 != 0x06) {
        let aio = d.2 == 0x07 || d.2 == 0x11;
        sorted.push(d);
        if aio { sorted.extend(caps.iter().cloned()); }
    }
    sorted
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    super::hid_find(ctx, 0x1B1C, &[0x0C3F], Some(0), Some(0xFF42)).into_iter().map(|d| match ctx.hid.open_path(d.path()) {
        Ok(dev) => {
            let fw = cmd(&dev, &[0x02, 0x13], &[], None);
            let version = if fw.len() > 7 { format!("v{}.{}.{}", fw[4], fw[5], fw[6] as u16 | (fw[7] as u16) << 8) } else { String::new() };
            cmd(&dev, &[0x01, 0x03, 0x00, 0x02], &[], None);
            let zones = chain(&dev).into_iter().map(|(n, l, _)| Zone::fixed(&n, 1, l)).collect::<Vec<_>>();
            if zones.is_empty() { cmd(&dev, &[0x01, 0x03, 0x00, 0x01], &[], None); return Detected::Err("Corsair iCUE LINK System Hub: no lit devices found on the chain (is iCUE running? close it first)".into()); }
            Detected::Ok(Box::new(Link { dev, last: None, sent: Instant::now(), info: Info {
                name: "Corsair iCUE LINK System Hub".into(), vendor: "Corsair".into(), kind: "LED Controller".into(), description: "Corsair iCUE LINK fans, AIOs and accessories".into(),
                location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(), version,
                zones, modes: vec![Mode::direct(-1)], min_frame_ms: 40, ..Default::default()
            } }))
        }
        Err(e) => Detected::Err(format!("Corsair iCUE LINK System Hub: {e} (close iCUE first)")),
    }).collect()
}
