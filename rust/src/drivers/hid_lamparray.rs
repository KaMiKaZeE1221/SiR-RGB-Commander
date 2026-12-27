//! Windows Dynamic Lighting / HID LampArray devices (HID usage page 59, usage 01), from the HID Lighting and
//! Illumination spec and OpenRGB's HIDLampArrayController. Report ids come from the device's report descriptor:
//!   LampArrayAttributes (usage 02, feature): lamp count u16, bounding box, kind u32, min update interval u32
//!   LampAttributesRequest (20) lamp id u16 -> LampAttributesResponse (22) per lamp, auto-incrementing:
//!     id u16, x / y / z µm u32, latency u32, purposes u32, level counts, programmable, key
//!   LampMultiUpdate (50): count, flags (1 = update complete), 8 lamp ids u16, 8 × R G B intensity
//!   LampArrayControl (70): autonomous mode (0 = host controls the lamps, 1 = device's own lighting)
//! Lamps are ordered left to right (then top to bottom) so sweeping effects cross the device.
//! If Windows "Dynamic Lighting" is switched on for the device, Windows may hold it; turn it off in Settings.
use super::{path_of, Ctx};
use crate::device::{Battery, Detected, Device, Info, Mode, Rgb, Zone};
use hidapi::HidDevice;
use std::collections::HashMap;

#[derive(Default)]
struct Ids { attrs: u8, req: u8, resp: u8, multi: u8, range: u8, control: u8 }

struct Lamp { dev: HidDevice, info: Info, ids: Ids, order: Vec<u16>, last: Option<Vec<Rgb>> }

fn parse_ids(desc: &[u8]) -> Ids {
    let (mut pos, mut page, mut usage, mut coll, mut rid) = (0usize, 0u32, 0u32, 0u32, 0u32);
    let mut map: HashMap<u32, u32> = HashMap::new();
    while pos < desc.len() {
        let key = desc[pos];
        let (len, ks) = if key & 0xF0 == 0xF0 { (desc.get(pos + 1).copied().unwrap_or(0) as usize, 3) } else { (match key & 3 { 3 => 4, n => n as usize }, 1) };
        let val = |n: usize| -> u32 { if pos + n >= desc.len() { return 0; } (0..n).fold(0u32, |a, i| a | (desc[pos + 1 + i] as u32) << (8 * i)) };
        match key {
            0xA1 => { coll = usage; if page == 0x59 && rid != 0 { map.insert(coll, rid); } }
            0xC0 => { coll = 0; rid = 0; }
            _ => {}
        }
        match key & 0xFC {
            0x04 => page = val(len),
            0x08 => {
                usage = val(len);
                if len == 4 { let lp = usage >> 16; usage &= 0xFFFF; if lp == 0x59 && rid != 0 { map.insert(usage, rid); } }
            }
            0x84 => { rid = val(len); if page == 0x59 && coll != 0 { map.insert(coll, rid); } }
            _ => {}
        }
        if ks == 0 { break; }
        pos += len + ks;
    }
    let g = |u: u32| map.get(&u).copied().unwrap_or(0) as u8;
    Ids { attrs: g(0x02), req: g(0x20), resp: g(0x22), multi: g(0x50), range: g(0x60), control: g(0x70) }
}

fn u16le(b: &[u8], i: usize) -> u16 { u16::from_le_bytes([b[i], b[i + 1]]) }
fn u32le(b: &[u8], i: usize) -> u32 { u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) }

impl Lamp {
    fn control(&self, autonomous: u8) { let _ = self.dev.send_feature_report(&[self.ids.control, autonomous]); }
}

impl Device for Lamp {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    // Dynamic Lighting has no battery report of its own; over Bluetooth, Windows knows the level.
    fn battery(&mut self) -> Option<Battery> { super::bt_battery(self.info.location.trim_start_matches("HID: ")).map(|p| Battery { percent: p, charging: false }) }
    fn set_direct(&mut self) { self.control(0); self.last = None; }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        let n = self.order.len().min(colors.len());
        let mut i = 0;
        while i < n {
            let k = (n - i).min(8);
            let mut b = vec![0u8; 51];
            b[0] = self.ids.multi;
            b[1] = k as u8;
            b[2] = if i + k >= n { 1 } else { 0 };
            for j in 0..k {
                b[3 + 2 * j..5 + 2 * j].copy_from_slice(&self.order[i + j].to_le_bytes());
                let c = colors[i + j];
                b[19 + 4 * j..23 + 4 * j].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
            let _ = self.dev.send_feature_report(&b);
            i += k;
        }
        self.last = Some(colors.to_vec());
    }
    fn close(&mut self) { self.control(1); }
}

/// Vendors whose devices this app already drives with their own protocol: leave their LampArray side alone.
const NATIVE_VIDS: [u16; 8] = [0x1532, 0x046D, 0x1B1C, 0x03F0, 0x0951, 0x1038, 0x31E3, 0x1E7D];

/// Devices a built-in driver already runs. For ASUS that is only the USB models the Aura drivers know, so a
/// keyboard on the ROG Omni receiver (0B05:1ACE) or over Bluetooth is driven through Dynamic Lighting instead.
fn native(vid: u16, pid: u16) -> bool {
    if vid == 0x0B05 { return super::asus_aura_usb::PIDS.contains(&pid) || super::asus_aura_keyboard::MODELS.iter().any(|m| m.0 == pid); }
    NATIVE_VIDS.contains(&vid)
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for d in ctx.hid.device_list() {
        if d.usage_page() != 0x59 || d.usage() != 0x01 || native(d.vendor_id(), d.product_id()) || !seen.insert(path_of(d)) { continue; }
        let mut name = d.product_string().unwrap_or("LampArray device").trim().to_string();
        let dev = match ctx.hid.open_path(d.path()) { Ok(x) => x, Err(e) => { out.push(Detected::Err(format!("{name}: {e} (turn off Windows Dynamic Lighting for it, or close the maker's app)"))); continue; } };
        let mut desc = vec![0u8; 4096];
        let Ok(n) = dev.get_report_descriptor(&mut desc) else { continue };
        let ids = parse_ids(&desc[..n]);
        if [ids.attrs, ids.req, ids.resp, ids.multi, ids.range, ids.control].contains(&0) { continue; }
        let mut a = vec![0u8; 23];
        a[0] = ids.attrs;
        if dev.get_feature_report(&mut a).unwrap_or(0) < 23 { continue; }
        let count = u16le(&a, 1) as usize;
        let kind = u32le(&a, 15);
        if count == 0 { continue; }
        let _ = dev.send_feature_report(&[ids.req, 0, 0]);
        let mut lamps = vec![];
        for _ in 0..count {
            let mut r = vec![0u8; 29];
            r[0] = ids.resp;
            if dev.get_feature_report(&mut r).unwrap_or(0) < 15 { break; }
            lamps.push((u16le(&r, 1), u32le(&r, 3), u32le(&r, 7)));
        }
        if lamps.len() != count { lamps = (0..count as u16).map(|i| (i, i as u32, 0)).collect(); }
        lamps.sort_by_key(|l| (l.1, l.2));
        let kind_name = match kind { 1 => "Keyboard", 2 => "Mouse", 3 => "Gamepad", 11 => "Headset", 12 => "Microphone", 13 => "Speaker", _ => "Accessory" };
        let vendor = d.manufacturer_string().unwrap_or("").trim().to_string();
        // A wireless receiver names itself, not what is paired to it: say both.
        if name.to_ascii_lowercase().contains("receiver") { name = format!("{kind_name} on {}", title_case(&name)); }
        let min_ms = u32le(&a, 19).clamp(16, 200) as u64;
        out.push(Detected::Ok(Box::new(Lamp { dev, ids, order: lamps.iter().map(|l| l.0).collect(), last: None, info: Info {
            name: name.clone(), vendor: if vendor.is_empty() { "Dynamic Lighting".into() } else { vendor }, kind: kind_name.into(),
            description: format!("{name} (Windows Dynamic Lighting / HID LampArray)"),
            location: format!("HID: {}", path_of(d)), serial: d.serial_number().unwrap_or("").into(),
            zones: vec![Zone::fixed(kind_name, 1, count)], modes: vec![Mode::direct(-1)], min_frame_ms: min_ms, ..Default::default()
        } })));
    }
    out
}

fn title_case(s: &str) -> String {
    s.split_whitespace().map(|w| if w.len() <= 3 && w.chars().all(|c| c.is_ascii_uppercase()) { w.to_string() } else { let l = w.to_lowercase(); let mut c = l.chars(); c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default() }).collect::<Vec<_>>().join(" ")
}
