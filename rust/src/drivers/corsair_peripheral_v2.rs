//! Corsair keyboards, mice and mousemats on the "V2" protocol (K55 Pro … K100, Katar, Dark Core SE, M65 Ultra,
//! M75, Scimitar Elite, Ironclaw, MM700, and Slipstream wireless receivers), USB HID 1B1C:xxxx interface 1,
//! usage page FF42. From OpenRGB's CorsairPeripheralV2Controller. Reports are <id 0> <write cmd 08 / 09 wireless> …:
//!   01 03 00 02 software lighting / 01 03 00 01 hand back; 02 <reg> lighting control; 02 12 reads a paired device's PID
//!   0D <1> <ctrl> start, 06 01 <size lo hi> 00 00 data…, 07 01 data…, 05 01 00 stop.
//!   Data is R…, G…, B… blocks (ctrl 01), or 12 00 then R G B triplets (ctrl 22 on newer firmware).
//! Keyboards are listed as one strip in Corsair's LED order (not laid out by key position yet).
use super::{hid_read, hid_write, path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::time::{Duration, Instant};

struct V2 { pid: u16, name: &'static str, kind: &'static str, hw: bool, light_reg: u8, pkt: usize, zones: &'static [(&'static str, usize, i32)] }

const DEVICES: &[V2] = &[
    V2 { pid: 0x1B4B, name: "Corsair Dark Core RGB SE (Wired)", kind: "Mouse", hw: true, light_reg: 95, pkt: 65, zones: &[("Scroll Wheel", 1, 0), ("Side Buttons", 4, 1), ("Rear Left", 1, 5), ("Logo", 1, 6), ("Rear Right", 1, 7), ("DPI & Indicator Zone", 4, 8)] },
    V2 { pid: 0x1B7E, name: "Corsair Dark Core RGB Pro SE (Wired)", kind: "Mouse", hw: true, light_reg: 95, pkt: 65, zones: &[("Scroll Wheel", 1, 0), ("Side Buttons", 4, 1), ("Rear Left", 1, 5), ("Logo", 1, 6), ("Rear Right", 1, 7), ("DPI & Indicator Zone", 4, 8)] },
    V2 { pid: 0x1B5E, name: "Corsair Harpoon Wireless (Wired)", kind: "Mouse", hw: false, light_reg: 95, pkt: 65, zones: &[("Indicator", 1, 0), ("Logo", 1, 1)] },
    V2 { pid: 0x1B4C, name: "Corsair Ironclaw Wireless (Wired)", kind: "Mouse", hw: false, light_reg: 95, pkt: 65, zones: &[("Logo", 1, 0), ("Scroll Wheel", 1, 1), ("Buttons", 1, 2), ("Side Zone", 3, 3)] },
    V2 { pid: 0x2B32, name: "Corsair Ironclaw Wireless SE (Wired)", kind: "Mouse", hw: false, light_reg: 95, pkt: 65, zones: &[("Logo", 1, 0), ("Scroll Wheel", 1, 1), ("Buttons", 1, 2), ("Side Zone", 3, 3)] },
    V2 { pid: 0x1B93, name: "Corsair Katar Pro", kind: "Mouse", hw: true, light_reg: 95, pkt: 65, zones: &[("Scroll Wheel", 1, 0), ("DPI", 1, 1)] },
    V2 { pid: 0x1BBA, name: "Corsair Katar Pro V2", kind: "Mouse", hw: true, light_reg: 95, pkt: 65, zones: &[("Scroll Wheel", 1, 0), ("DPI", 1, 1)] },
    V2 { pid: 0x1BAC, name: "Corsair Katar Pro XT", kind: "Mouse", hw: true, light_reg: 95, pkt: 65, zones: &[("Scroll Wheel", 1, 0), ("DPI", 1, 1)] },
    V2 { pid: 0x1BA4, name: "Corsair K55 RGB PRO", kind: "Keyboard", hw: false, light_reg: 95, pkt: 65, zones: &[("Keyboard", 6, 0)] },
    V2 { pid: 0x1B6E, name: "Corsair K57 RGB (Wired)", kind: "Keyboard", hw: false, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 137, -1)] },
    V2 { pid: 0x1BAF, name: "Corsair K65 Mini", kind: "Keyboard", hw: true, light_reg: 110, pkt: 1025, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x1BA0, name: "Corsair K60 RGB PRO", kind: "Keyboard", hw: false, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x1B8D, name: "Corsair K60 RGB PRO SE", kind: "Keyboard", hw: false, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x1BAD, name: "Corsair K60 RGB PRO Low Profile", kind: "Keyboard", hw: false, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x1BC7, name: "Corsair K60 RGB PRO TKL Black", kind: "Keyboard", hw: true, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x1BED, name: "Corsair K60 RGB PRO TKL White", kind: "Keyboard", hw: true, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x1BFD, name: "Corsair K70 Core RGB", kind: "Keyboard", hw: true, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x1B73, name: "Corsair K70 RGB TKL", kind: "Keyboard", hw: true, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 129, -1)] },
    V2 { pid: 0x1BB6, name: "Corsair K70 PRO MINI WIRELESS Black", kind: "Keyboard", hw: true, light_reg: 95, pkt: 1025, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x1BD3, name: "Corsair K70 PRO MINI WIRELESS White", kind: "Keyboard", hw: true, light_reg: 95, pkt: 1025, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x2B01, name: "Corsair K70 Core RGB TKL", kind: "Keyboard", hw: true, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 123, -1)] },
    V2 { pid: 0x1BB9, name: "Corsair K70 RGB TKL Champion Series", kind: "Keyboard", hw: true, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 129, -1)] },
    V2 { pid: 0x1BC4, name: "Corsair K70 RGB PRO", kind: "Keyboard", hw: true, light_reg: 95, pkt: 129, zones: &[("Keyboard (keys in Corsair order)", 142, -1)] },
    V2 { pid: 0x1BB3, name: "Corsair K70 RGB PRO V2", kind: "Keyboard", hw: true, light_reg: 95, pkt: 1025, zones: &[("Keyboard (keys in Corsair order)", 142, -1)] },
    V2 { pid: 0x1BD4, name: "Corsair K70 PRO OPX White", kind: "Keyboard", hw: true, light_reg: 95, pkt: 1025, zones: &[("Keyboard (keys in Corsair order)", 142, -1)] },
    V2 { pid: 0x1B89, name: "Corsair K95 RGB PLATINUM XT", kind: "Keyboard", hw: true, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 156, -1)] },
    V2 { pid: 0x1B7D, name: "Corsair K100 MX Red", kind: "Keyboard", hw: true, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 193, -1)] },
    V2 { pid: 0x1B7C, name: "Corsair K100 RGB Optical", kind: "Keyboard", hw: true, light_reg: 95, pkt: 1025, zones: &[("Keyboard (keys in Corsair order)", 193, -1)] },
    V2 { pid: 0x1BC5, name: "Corsair K100 RGB Optical", kind: "Keyboard", hw: true, light_reg: 95, pkt: 65, zones: &[("Keyboard (keys in Corsair order)", 193, -1)] },
    V2 { pid: 0x1B70, name: "Corsair M55 RGB PRO", kind: "Mouse", hw: false, light_reg: 95, pkt: 65, zones: &[("Middle Button", 1, 0), ("Logo", 1, 1)] },
    V2 { pid: 0x1B9E, name: "Corsair M65 RGB Ultra Wired", kind: "Mouse", hw: false, light_reg: 95, pkt: 65, zones: &[("Logo", 1, 0), ("Scroll Wheel", 1, 1), ("Indicator", 1, 2)] },
    V2 { pid: 0x1BB5, name: "Corsair M65 RGB Ultra Wireless (Wired)", kind: "Mouse", hw: true, light_reg: 95, pkt: 65, zones: &[("Logo", 1, 0), ("DPI", 1, 1)] },
    V2 { pid: 0x1BF0, name: "Corsair M75 Gaming Mouse", kind: "Mouse", hw: true, light_reg: 95, pkt: 65, zones: &[("Logo", 1, 0), ("Scroll Wheel", 1, 1)] },
    V2 { pid: 0x1BF1, name: "Corsair M75 Wireless (Wired)", kind: "Mouse", hw: true, light_reg: 95, pkt: 65, zones: &[("Logo", 1, 0), ("Bottom", 1, 1)] },
    V2 { pid: 0x1BE3, name: "Corsair Scimitar Elite RGB", kind: "Mouse", hw: true, light_reg: 95, pkt: 65, zones: &[("Logo", 1, 0), ("Scroll Wheel", 1, 1), ("Front Right", 1, 2), ("Side Buttons", 1, 3), ("Front Left", 1, 4)] },
    V2 { pid: 0x1B9B, name: "Corsair MM700", kind: "Mousemat", hw: false, light_reg: 95, pkt: 65, zones: &[("Left", 1, 0), ("Right", 1, 1), ("Logo", 1, 2)] },
    V2 { pid: 0x1BC9, name: "Corsair MM700 3XL", kind: "Mousemat", hw: false, light_reg: 95, pkt: 65, zones: &[("Left", 1, 0), ("Right", 1, 1), ("Logo", 1, 2)] },
];
const DONGLES: [u16; 5] = [0x1BA6, 0x1B66, 0x1B65, 0x1BDC, 0x2B00];

struct Cv2 { dev: HidDevice, info: Info, cmd: u8, pkt: usize, triplets: bool, skip_reads: bool, ctrl: u8, last: Option<Vec<Rgb>>, sent: Instant }

fn send(dev: &HidDevice, cmd: u8, pkt: usize, body: &[u8], read: bool) -> Vec<u8> {
    let mut b = vec![0u8, cmd];
    b.extend_from_slice(body);
    hid_write(dev, &b, pkt);
    if read { hid_read(dev, 50) } else { vec![] }
}

impl Cv2 {
    fn tx(&self, body: &[u8]) -> Vec<u8> { send(&self.dev, self.cmd, self.pkt, body, !self.skip_reads) }
    fn push(&mut self, colors: &[Rgb]) {
        let n = colors.len();
        let data: Vec<u8> = if self.triplets {
            let mut d = vec![0x12, 0x00];
            for c in colors { d.extend_from_slice(c); }
            d
        } else {
            let mut d = vec![0u8; n * 3];
            for (i, c) in colors.iter().enumerate() { d[i] = c[0]; d[n + i] = c[1]; d[2 * n + i] = c[2]; }
            d
        };
        self.tx(&[0x0D, 0x01, self.ctrl]);
        let first = (self.pkt - 8).min(data.len());
        let mut b = vec![0x06, 0x01, (data.len() & 0xFF) as u8, (data.len() >> 8) as u8, 0, 0];
        b.extend_from_slice(&data[..first]);
        self.tx(&b);
        let mut at = first;
        while at < data.len() {
            let k = (self.pkt - 4).min(data.len() - at);
            let mut b = vec![0x07, 0x01];
            b.extend_from_slice(&data[at..at + k]);
            send(&self.dev, self.cmd, self.pkt, &b, false);
            sleep_ms(2);
            at += k;
        }
        self.tx(&[0x05, 0x01, 0x00]);
        self.sent = Instant::now();
    }
}

impl Device for Cv2 {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.push(colors);
        self.last = Some(colors.to_vec());
    }
    fn idle(&mut self) {
        if self.sent.elapsed() > Duration::from_secs(25) { if let Some(l) = self.last.clone() { self.push(&l); } }
    }
    fn close(&mut self) { self.tx(&[0x01, 0x03, 0x00, 0x01]); }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    for d in super::hid_find(ctx, 0x1B1C, &[], Some(1), Some(0xFF42)) {
        let usb_pid = d.product_id();
        let dongle = DONGLES.contains(&usb_pid);
        if !dongle && !DEVICES.iter().any(|x| x.pid == usb_pid) { continue; }
        let dev = match ctx.hid.open_path(d.path()) { Ok(x) => x, Err(e) => { out.push(Detected::Err(format!("Corsair peripheral {usb_pid:04X}: {e} (close iCUE first)"))); continue; } };
        let mut cmd = if dongle { 0x09 } else { 0x08 };
        let mut skip_reads = false;
        let mut ctrl = 0x22;
        if usb_pid == 0x1B6E { cmd = 0x80; ctrl = 0x01; skip_reads = true; }
        let mut pid = usb_pid;
        if dongle {
            for _ in 0..8 {
                let mut r = send(&dev, cmd, 65, &[0x02, 0x12], true);
                if r.is_empty() { r = send(&dev, cmd, 1025, &[0x02, 0x12], true); }
                let v = if r.len() > 6 && r[2] == 0 { u32::from_le_bytes([r[3], r[4], r[5], r[6]]) } else { 0 };
                if v != 0 { pid = v as u16; break; }
                sleep_ms(120);
            }
        }
        let Some(m) = DEVICES.iter().find(|x| x.pid == pid) else { continue };
        let pkt = m.pkt.max(65);
        if ctrl == 0x22 && !matches!(pid, 0x1B7C | 0x1BC5 | 0x1B7D | 0x1BB6 | 0x1BD3 | 0x1BB3 | 0x1BAF | 0x1BD4) {
            let r = send(&dev, cmd, pkt, &[0x0D, 0x00, ctrl], true);
            if r.get(2).copied().unwrap_or(0) > 0 { ctrl = 0x01; }
            send(&dev, cmd, pkt, &[0x0D, 0x00, ctrl], true);
            send(&dev, cmd, pkt, &[0x05, 0x01, 0x00], true);
        }
        send(&dev, cmd, pkt, &[0x01, 0x03, 0x00, 0x02], !skip_reads);
        send(&dev, cmd, pkt, &[0x02, m.light_reg, 0x00, 0x00], !skip_reads);
        let name = if dongle { format!("{} (wireless)", m.name.trim_end_matches(" (Wired)")) } else { m.name.to_string() };
        out.push(Detected::Ok(Box::new(Cv2 { dev, cmd, pkt, triplets: m.hw && ctrl == 0x22, skip_reads, ctrl, last: None, sent: Instant::now(), info: Info {
            name: name.clone(), vendor: "Corsair".into(), kind: m.kind.into(), description: name,
            location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
            zones: m.zones.iter().map(|z| Zone::fixed(z.0, if z.1 > 1 { 1 } else { 0 }, z.1)).collect(),
            modes: vec![Mode::direct(-1)], min_frame_ms: if dongle { 50 } else { 33 }, ..Default::default()
        } })));
    }
    out
}
