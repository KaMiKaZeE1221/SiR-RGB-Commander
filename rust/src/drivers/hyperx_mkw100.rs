//! HyperX Alloy MKW100 (USB 03F0:0B8F): 64-byte feature reports (no report ID) on interface 0.
//! Every lighting change is one complete transaction (handshake, begin, colours, mode options,
//! per-key table, commit, end); partial sequences are ignored by the keyboard. A transaction takes
//! about 0.4 s, so the engine only sends this device a frame when the lighting changes (slow_direct).

use super::{path_of, Ctx};
use crate::device::{sleep_ms, Detected, Device, HwOpts, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;

const VID: u16 = 0x03F0;
const PID: u16 = 0x0B8F;
const ROWS: usize = 6;
const COLS: usize = 24;
const SLOTS: usize = ROWS * COLS;
const M_STATIC: u8 = 0x04;
const M_BREATHING: u8 = 0x01;
const M_RAINBOW: u8 = 0x05;
const M_PERKEY: u8 = 0x80;

fn pkt(head: &[u8], tail: &[u8]) -> [u8; 64] {
    let mut a = [0u8; 64];
    a[..head.len()].copy_from_slice(head);
    a[64 - tail.len()..].copy_from_slice(tail);
    a
}

struct Kb { dev: HidDevice, info: Info, last: Option<Vec<Rgb>> }

impl Kb {
    fn feat(&self, bytes: &[u8]) { let mut b = vec![0u8]; b.extend_from_slice(bytes); let _ = self.dev.send_feature_report(&b); }
    fn get(&self) -> Option<Vec<u8>> {
        let mut b = [0u8; 65];
        match self.dev.get_feature_report(&mut b) { Ok(n) if n >= 65 => Some(b[1..65].to_vec()), Ok(n) => Some(b[..n].to_vec()), Err(_) => None }
    }
    /// Sends a command and waits until the keyboard reports it done.
    fn cmd(&self, head: &[u8]) -> bool {
        self.feat(&pkt(head, &[]));
        for _ in 0..60 {
            sleep_ms(5);
            if let Some(r) = self.get() { if r.len() > 3 && r[0] == head[0] && r[1] == head[1] && r[3] == 1 { return true; } }
        }
        false
    }
    fn apply(&self, mode: u8, c: Rgb, table: Option<&[Rgb]>) {
        let per_key = mode == M_PERKEY;
        let mut seq: Vec<Vec<u8>> = vec![
            pkt(&[0x01, c[0], c[1], c[2]], &[0x05, if per_key { 0x04 } else { 0x03 }]).to_vec(),
            pkt(&[0x03], &[0x05, 0x03]).to_vec(),
            pkt(&[0x04, c[0], c[1], c[2]], &[0x05, 0x00]).to_vec(),
            pkt(&[0x05], if per_key { &[0x05, 0x03][..] } else if mode == M_RAINBOW { &[0x02, 0x05, 0x02][..] } else { &[0x05, 0x05][..] }).to_vec(),
            if per_key { pkt(&[0x08, 0xff, 0x97, 0x00, 0x00, 0x68, 0xff, 0x00, 0x68, 0xff, 0xff, 0x00, 0x9e, 0x00, 0xff, 0x67], &[0x01, 0x01, 0x05, 0x05]).to_vec() }
            else { let mut h = vec![0x08]; h.extend([0xff; 15]); pkt(&h, &[0x01, 0x00, 0x05, 0x03]).to_vec() },
        ];
        if let (true, Some(t)) = (per_key, table) {
            for p in 0..SLOTS / 16 { let mut a = vec![]; for k in 0..16 { a.push(0x80); a.extend_from_slice(&t[p * 16 + k]); } seq.push(a); }
        }
        seq.push(pkt(&[mode, 0x05], &[0xaa, 0x55]).to_vec());
        if !self.cmd(&[0x04, 0xE0]) { return; }
        if !self.cmd(&[0x04, 0x0A, 0, 0, 0, 0, 0, 0, 0x0F]) { return; }
        for s in &seq { self.feat(s); sleep_ms(15); }
        self.cmd(&[0x04, 0x02]);
    }
}

impl Device for Kb {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) { self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        let c: Vec<Rgb> = (0..COLS).map(|i| colors.get(i).copied().unwrap_or([0, 0, 0])).collect();
        if self.last.as_ref() == Some(&c) { return; }
        let mut table = vec![[0u8; 3]; SLOTS];
        for r in 0..ROWS { for k in 0..COLS { table[r * COLS + k] = c[k]; } }
        self.apply(M_PERKEY, [0, 0, 0], Some(&table));
        self.last = Some(c);
    }
    fn set_hardware_mode(&mut self, m: &Mode, opts: &HwOpts) {
        self.last = None;
        let col = opts.colors.as_ref().and_then(|c| c.first().copied()).or(m.colors.first().copied()).unwrap_or([255, 255, 255]);
        if m.name == "Off" { self.apply(M_STATIC, [0, 0, 0], None); } else { self.apply(m.value as u8, col, None); }
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let Some(d) = ctx.hid.device_list().find(|d| d.vendor_id() == VID && d.product_id() == PID && d.interface_number() == 0 && d.usage_page() == 1 && d.usage() == 6) else { return vec![] };
    let r = ctx.hid.open_path(d.path()).map_err(|e| e.to_string()).and_then(|dev| {
        let kb = Kb {
            dev, last: None,
            info: Info {
                name: "HyperX Alloy MKW100".into(), vendor: "HyperX".into(), kind: "Keyboard".into(), description: "HyperX keyboard (per-key RGB)".into(),
                location: format!("HID: {}", path_of(d)), zones: vec![Zone::fixed("Keys (columns)", 1, COLS)],
                modes: vec![
                    Mode::direct(M_PERKEY as i32),
                    Mode::one_color("Static", M_STATIC as i32, 0, [255, 0, 0]),
                    Mode::one_color("Breathing", M_BREATHING as i32, 0, [255, 0, 0]),
                    Mode::new("Rainbow", M_RAINBOW as i32),
                    Mode::new("Off", 0),
                ],
                min_frame_ms: 450, slow_direct: true, hw_assist: true, ..Default::default()
            },
        };
        if kb.cmd(&[0x04, 0xE0]) { Ok(kb) } else { Err("keyboard did not answer the lighting handshake".to_string()) }
    });
    vec![match r { Ok(k) => Detected::Ok(Box::new(k)), Err(e) => Detected::Err(format!("HyperX Alloy MKW100: {e}")) }]
}
