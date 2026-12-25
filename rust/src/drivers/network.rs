//! Lights on the home network, found automatically when "Network lights" is turned on in Settings
//! (plus any addresses typed there). Protocols as documented by the makers and used by OpenRGB:
//!   WLED: found by mDNS (_wled._tcp) or address; LED count from GET /json/info; colours as UDP "DNRGB"
//!     realtime packets to port 21324 (04 <timeout s> <start hi lo> RGB…, up to 489 LEDs each). WLED goes back
//!     to its own effect 2 seconds after the last packet.
//!   WiZ: UDP 38899 JSON (getPilot / getSystemConfig to find, setPilot r g b dimming to set).
//!   LIFX: UDP 56700 binary LAN protocol (GetService 2, GetLabel 23, SetPower 21, SetColor 102 in HSBK).
//!   Yeelight: SSDP search on 239.255.255.250:1982, then JSON over TCP 55443 (set_power, start_cf).
//!     "LAN Control" must be on in the Yeelight app; bulbs accept about one command a second.
//!   Govee: LAN API (multicast scan to 4001, replies on 4002, commands to 4003: turn, colorwc, and the
//!     per-segment "razer" stream on models that have it). "LAN Control" must be on in the Govee app.
//!   Elgato Light Strip: mDNS (_elg._tcp), HTTP PUT :9123/elgato/lights with hue / saturation / brightness.
//!   Philips Hue (after pairing with the bridge's link button): REST API v1, PUT /api/<user>/lights/<id>/state
//!     with xy colour, about 10 updates a second shared by all the bridge's lights.
//!   Nanoleaf (after pairing by holding the power button): "extControl" streaming, one colour per panel
//!     over UDP (v2 to port 60222; v1 for the original Light Panels).
use super::Ctx;
use crate::device::{Detected, Device, Info, Mode, Rgb, Zone};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

const LISTEN: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, PartialEq, Debug)]
enum K { Wled, Wiz, Lifx, Yeelight, Govee, Elgato, Hue, Nanoleaf }

struct Found { k: K, ip: Ipv4Addr, name: String, leds: usize, extra: String }

// ---------------------------------------------------------------- small helpers
fn udp() -> Option<UdpSocket> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = s.set_broadcast(true);
    let _ = s.set_read_timeout(Some(Duration::from_millis(150)));
    Some(s)
}

/// Collects (sender, payload) pairs until the listening time is up.
fn collect(s: &UdpSocket, until: Instant) -> Vec<(Ipv4Addr, Vec<u8>)> {
    let mut out = vec![];
    let mut buf = [0u8; 2048];
    while Instant::now() < until {
        if let Ok((n, SocketAddr::V4(a))) = s.recv_from(&mut buf) { out.push((*a.ip(), buf[..n].to_vec())); }
    }
    out
}

fn http(ip: Ipv4Addr, port: u16, method: &str, path: &str, body: &str, timeout_ms: u64) -> Option<String> {
    let t = Duration::from_millis(timeout_ms);
    let mut s = TcpStream::connect_timeout(&SocketAddr::new(IpAddr::V4(ip), port), t).ok()?;
    let _ = s.set_read_timeout(Some(t));
    let _ = s.set_write_timeout(Some(t));
    let req = format!("{method} {path} HTTP/1.0\r\nHost: {ip}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    s.write_all(req.as_bytes()).ok()?;
    let mut r = vec![];
    let _ = s.read_to_end(&mut r);
    let text = String::from_utf8_lossy(&r).to_string();
    let (head, rest) = text.split_once("\r\n\r\n")?;
    if !head.starts_with("HTTP/1.") || !head.split(' ').nth(1).is_some_and(|c| c.starts_with('2')) { return None; }
    Some(rest.to_string())
}

fn hsv(c: Rgb) -> (f32, f32, f32) {
    let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 { 0.0 } else if max == r { 60.0 * (((g - b) / d) % 6.0) } else if max == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
    (if h < 0.0 { h + 360.0 } else { h }, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for ch in data.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= ch.len() { out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char); } else { out.push('='); }
        }
    }
    out
}

fn mdns_query(service: &str) -> Vec<u8> {
    let mut q = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in service.split('.') { q.push(label.len() as u8); q.extend_from_slice(label.as_bytes()); }
    q.extend([0, 0, 12, 0x80, 1]); // PTR, class IN with the "unicast reply" bit
    q
}

fn contains(hay: &[u8], needle: &[u8]) -> bool { hay.windows(needle.len()).any(|w| w == needle) }

// ---------------------------------------------------------------- LIFX packets
fn lifx(kind: u16, tagged: bool, seq: u8, payload: &[u8]) -> Vec<u8> {
    let size = 36 + payload.len();
    let mut b = vec![0u8; size];
    b[0..2].copy_from_slice(&(size as u16).to_le_bytes());
    let proto: u16 = 1024 | 0x1000 | if tagged { 0x2000 } else { 0 };
    b[2..4].copy_from_slice(&proto.to_le_bytes());
    b[4..8].copy_from_slice(&0x5352_4742u32.to_le_bytes());
    b[23] = seq;
    b[32..34].copy_from_slice(&kind.to_le_bytes());
    b[36..].copy_from_slice(payload);
    b
}
fn lifx_type(p: &[u8]) -> u16 { if p.len() >= 36 { u16::from_le_bytes([p[32], p[33]]) } else { 0 } }

// ---------------------------------------------------------------- discovery
fn discover(manual: &[Ipv4Addr]) -> Vec<Found> {
    let until = Instant::now() + LISTEN;
    let bcast = SocketAddr::from(([255, 255, 255, 255], 0));
    let at = |ip: Ipv4Addr, port: u16| SocketAddr::new(IpAddr::V4(ip), port);
    let results: Vec<Vec<Found>> = std::thread::scope(|s| {
        let jobs = vec![
            // WLED and Elgato through mDNS
            s.spawn(|| {
                let Some(sock) = udp() else { return vec![] };
                for svc in ["_wled._tcp.local", "_elg._tcp.local"] { let _ = sock.send_to(&mdns_query(svc), "224.0.0.251:5353"); }
                let mut wled: Vec<Ipv4Addr> = manual.to_vec();
                let mut elg = vec![];
                for (ip, p) in collect(&sock, until) {
                    if contains(&p, b"_wled") && !wled.contains(&ip) { wled.push(ip); }
                    if contains(&p, b"_elg") && !elg.contains(&ip) { elg.push(ip); }
                }
                let mut out = vec![];
                for ip in wled {
                    let Some(body) = http(ip, 80, "GET", "/json/info", "", 800) else { continue };
                    let Ok(v) = serde_json::from_str::<Value>(&body) else { continue };
                    let n = v["leds"]["count"].as_u64().unwrap_or(0) as usize;
                    if n == 0 { continue; }
                    out.push(Found { k: K::Wled, ip, name: v["name"].as_str().unwrap_or("WLED").to_string(), leds: n, extra: String::new() });
                }
                for ip in elg {
                    let Some(body) = http(ip, 9123, "GET", "/elgato/accessory-info", "", 800) else { continue };
                    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                    let product = v["productName"].as_str().unwrap_or("");
                    if !product.to_lowercase().contains("strip") { continue; } // Key Lights are white only
                    let name = v["displayName"].as_str().filter(|x| !x.is_empty()).unwrap_or(product).to_string();
                    out.push(Found { k: K::Elgato, ip, name, leds: 1, extra: String::new() });
                }
                out
            }),
            // WiZ
            s.spawn(|| {
                let Some(sock) = udp() else { return vec![] };
                let q = br#"{"method":"getSystemConfig","params":{}}"#;
                let _ = sock.send_to(q, SocketAddr::new(bcast.ip(), 38899));
                for ip in manual { let _ = sock.send_to(q, at(*ip, 38899)); }
                let mut out: Vec<Found> = vec![];
                for (ip, p) in collect(&sock, until) {
                    let Ok(v) = serde_json::from_slice::<Value>(&p) else { continue };
                    if v["method"] != "getSystemConfig" || out.iter().any(|f| f.ip == ip) { continue; }
                    let module = v["result"]["moduleName"].as_str().unwrap_or("").to_string();
                    out.push(Found { k: K::Wiz, ip, name: if module.is_empty() { "WiZ light".into() } else { format!("WiZ {module}") }, leds: 1, extra: String::new() });
                }
                out
            }),
            // LIFX
            s.spawn(|| {
                let Some(sock) = udp() else { return vec![] };
                let get = lifx(2, true, 0, &[]);
                let _ = sock.send_to(&get, SocketAddr::new(bcast.ip(), 56700));
                for ip in manual { let _ = sock.send_to(&get, at(*ip, 56700)); }
                let mut ips: Vec<Ipv4Addr> = vec![];
                let mut labels: Vec<(Ipv4Addr, String)> = vec![];
                let mid = Instant::now() + LISTEN / 2;
                for (ip, p) in collect(&sock, mid) { if lifx_type(&p) == 3 && !ips.contains(&ip) { ips.push(ip); } }
                for ip in &ips { let _ = sock.send_to(&lifx(23, false, 1, &[]), at(*ip, 56700)); }
                for (ip, p) in collect(&sock, until) {
                    if lifx_type(&p) == 25 && p.len() >= 68 {
                        let raw = &p[36..68];
                        let end = raw.iter().position(|&c| c == 0).unwrap_or(32);
                        labels.push((ip, String::from_utf8_lossy(&raw[..end]).to_string()));
                    }
                }
                ips.into_iter().map(|ip| {
                    let label = labels.iter().find(|l| l.0 == ip).map(|l| l.1.clone()).filter(|l| !l.is_empty()).unwrap_or_else(|| "LIFX light".into());
                    Found { k: K::Lifx, ip, name: label, leds: 1, extra: String::new() }
                }).collect()
            }),
            // Yeelight
            s.spawn(|| {
                let Some(sock) = udp() else { return vec![] };
                let q = b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1982\r\nMAN: \"ssdp:discover\"\r\nST: wifi_bulb\r\n";
                let _ = sock.send_to(q, "239.255.255.250:1982");
                for ip in manual { let _ = sock.send_to(q, at(*ip, 1982)); }
                let mut out: Vec<Found> = vec![];
                for (ip, p) in collect(&sock, until) {
                    let text = String::from_utf8_lossy(&p).to_string();
                    if !text.to_lowercase().contains("yeelight://") || out.iter().any(|f| f.ip == ip) { continue; }
                    let field = |k: &str| text.lines().find_map(|l| l.split_once(':').filter(|(a, _)| a.trim().eq_ignore_ascii_case(k)).map(|(_, b)| b.trim().to_string())).unwrap_or_default();
                    if !field("support").contains("set_rgb") && !field("support").contains("start_cf") { continue; }
                    let name = field("name");
                    let model = field("model");
                    out.push(Found { k: K::Yeelight, ip, name: if name.is_empty() { format!("Yeelight {model}").trim().to_string() } else { name }, leds: 1, extra: String::new() });
                }
                out
            }),
            // Govee
            s.spawn(|| {
                let Ok(sock) = UdpSocket::bind("0.0.0.0:4002") else { return vec![] };
                let _ = sock.set_read_timeout(Some(Duration::from_millis(150)));
                let q = br#"{"msg":{"cmd":"scan","data":{"account_topic":"reserve"}}}"#;
                let _ = sock.send_to(q, "239.255.255.250:4001");
                for ip in manual { let _ = sock.send_to(q, at(*ip, 4001)); }
                let mut out: Vec<Found> = vec![];
                for (ip, p) in collect(&sock, until) {
                    let Ok(v) = serde_json::from_slice::<Value>(&p) else { continue };
                    let d = &v["msg"]["data"];
                    if v["msg"]["cmd"] != "scan" { continue; }
                    let ip = d["ip"].as_str().and_then(|x| x.parse().ok()).unwrap_or(ip);
                    if out.iter().any(|f| f.ip == ip) { continue; }
                    let sku = d["sku"].as_str().unwrap_or("").to_string();
                    let leds = GOVEE_SEGMENTS.iter().find(|g| g.0 == sku).map(|g| g.1).unwrap_or(1);
                    out.push(Found { k: K::Govee, ip, name: format!("Govee {sku}").trim().to_string(), leds, extra: sku });
                }
                out
            }),
        ];
        jobs.into_iter().map(|j| j.join().unwrap_or_default()).collect()
    });
    results.into_iter().flatten().collect()
}

/// Govee models that take a colour per segment over the LAN ("razer" stream), from OpenRGB's table.
const GOVEE_SEGMENTS: &[(&str, usize)] = &[
    ("H6022", 132), ("H6046", 20), ("H612F", 12), ("H619A", 20), ("H70B1", 20), ("H607C", 174), ("H6069", 20),
];

// ---------------------------------------------------------------- device
struct Net { k: K, ip: Ipv4Addr, sock: Option<UdpSocket>, info: Info, last: Option<Vec<Rgb>>, sent: Instant, seq: u8, segments: bool, was_black: bool,
    /// Hue: "<user>/lights/<id>"; Nanoleaf: auth token
    path: String, panels: Vec<u16>, stream: Option<SocketAddr>, v1: bool }

impl Net {
    fn send_json(&self, port: u16, v: &Value) {
        if let Some(s) = &self.sock { let _ = s.send_to(v.to_string().as_bytes(), SocketAddr::new(IpAddr::V4(self.ip), port)); }
    }
    fn yeelight(&self, method: &str, params: Value) {
        let t = Duration::from_millis(400);
        if let Ok(mut s) = TcpStream::connect_timeout(&SocketAddr::new(IpAddr::V4(self.ip), 55443), t) {
            let _ = s.set_write_timeout(Some(t));
            let _ = s.write_all(format!("{}\r\n", json!({ "id": 1, "method": method, "params": params })).as_bytes());
        }
    }
    fn push(&mut self, c: &[Rgb]) {
        let first = c.first().copied().unwrap_or([0, 0, 0]);
        let black = first == [0, 0, 0];
        match self.k {
            K::Wled => {
                let Some(s) = &self.sock else { return };
                for (n, chunk) in c.chunks(489).enumerate() {
                    let start = n * 489;
                    let mut b = vec![4u8, 2, (start >> 8) as u8, start as u8];
                    for x in chunk { b.extend_from_slice(x); }
                    let _ = s.send_to(&b, SocketAddr::new(IpAddr::V4(self.ip), 21324));
                }
            }
            K::Wiz => {
                let max = *first.iter().max().unwrap_or(&0);
                if max == 0 { self.send_json(38899, &json!({ "method": "setPilot", "params": { "state": false } })); }
                else {
                    // WiZ takes the colour at full strength and a separate dimming level (10-100 %)
                    let k = 255.0 / max as f32;
                    let s = |v: u8| ((v as f32 * k).round() as u32).min(255);
                    let dim = ((max as f32 / 255.0 * 100.0).round() as u32).clamp(10, 100);
                    self.send_json(38899, &json!({ "method": "setPilot", "params": { "r": s(first[0]), "g": s(first[1]), "b": s(first[2]), "c": 0, "w": 0, "dimming": dim, "state": true } }));
                }
            }
            K::Lifx => {
                let (h, sat, v) = hsv(first);
                let mut p = vec![0u8];
                for x in [(h / 360.0 * 65535.0) as u16, (sat * 65535.0) as u16, (v * 65535.0) as u16, 3500u16] { p.extend(x.to_le_bytes()); }
                p.extend(((self.info.min_frame_ms as u32).min(1000)).to_le_bytes());
                self.seq = self.seq.wrapping_add(1);
                let pkt = lifx(102, false, self.seq, &p);
                if let Some(s) = &self.sock { let _ = s.send_to(&pkt, SocketAddr::new(IpAddr::V4(self.ip), 56700)); }
            }
            K::Yeelight => {
                if black { self.yeelight("set_power", json!(["off", "smooth", 300])); }
                else {
                    if self.was_black { self.yeelight("set_power", json!(["on", "sudden", 0, 2])); }
                    let max = *first.iter().max().unwrap_or(&0) as u32;
                    let bright = (max * 100 / 255).max(1);
                    let k = 255.0 / max as f32;
                    let rgb = first.iter().fold(0u32, |a, &v| (a << 8) | ((v as f32 * k).round() as u32).min(255));
                    let dur = (self.info.min_frame_ms).max(50);
                    self.yeelight("start_cf", json!([1, 1, format!("{dur},1,{rgb},{bright}")]));
                }
            }
            K::Govee => {
                if self.segments {
                    let n = c.len().min(255);
                    let mut pkt = vec![0xBB, ((2 + 3 * n) >> 8) as u8, (2 + 3 * n) as u8, 0xB0, 0x00, n as u8];
                    for x in &c[..n] { pkt.extend_from_slice(x); }
                    let x = pkt.iter().fold(0u8, |a, b| a ^ b);
                    pkt.push(x);
                    self.send_json(4003, &json!({ "msg": { "cmd": "razer", "data": { "pt": base64(&pkt) } } }));
                } else {
                    if black != self.was_black { self.send_json(4003, &json!({ "msg": { "cmd": "turn", "data": { "value": if black { 0 } else { 1 } } } })); }
                    if !black { self.send_json(4003, &json!({ "msg": { "cmd": "colorwc", "data": { "color": { "r": first[0], "g": first[1], "b": first[2] }, "colorTemInKelvin": 0 } } })); }
                }
            }
            K::Elgato => {
                let (h, s, v) = hsv(first);
                let body = json!({ "numberOfLights": 1, "lights": [{ "on": if black { 0 } else { 1 }, "hue": h, "saturation": s * 100.0, "brightness": (v * 100.0).round() }] });
                let _ = http(self.ip, 9123, "PUT", "/elgato/lights", &body.to_string(), 500);
            }
            K::Hue => {
                let lin = |v: u8| { let v = v as f32 / 255.0; if v > 0.04045 { ((v + 0.055) / 1.055).powf(2.4) } else { v / 12.92 } };
                let (r, g, b) = (lin(first[0]), lin(first[1]), lin(first[2]));
                let x = r * 0.664511 + g * 0.154324 + b * 0.162028;
                let y = r * 0.283881 + g * 0.668433 + b * 0.047685;
                let z = r * 0.000088 + g * 0.072310 + b * 0.986039;
                let sum = (x + y + z).max(1e-6);
                let bri = (*first.iter().max().unwrap_or(&0) as u32 * 254 / 255).max(1);
                let tt = (self.info.min_frame_ms / 100).max(1);
                let body = if black { json!({ "on": false, "transitiontime": tt }) } else { json!({ "on": true, "xy": [x / sum, y / sum], "bri": bri, "transitiontime": tt }) };
                let _ = http(self.ip, 80, "PUT", &format!("/api/{}/state", self.path), &body.to_string(), 300);
            }
            K::Nanoleaf => {
                let (Some(sock), Some(to)) = (&self.sock, self.stream) else { return };
                let mut b = vec![];
                if self.v1 {
                    b.push(self.panels.len() as u8);
                    for (i, id) in self.panels.iter().enumerate() { let x = c.get(i).copied().unwrap_or([0, 0, 0]); b.extend([*id as u8, 1, x[0], x[1], x[2], 0, 1]); }
                } else {
                    b.extend((self.panels.len() as u16).to_be_bytes());
                    for (i, id) in self.panels.iter().enumerate() { let x = c.get(i).copied().unwrap_or([0, 0, 0]); b.extend(id.to_be_bytes()); b.extend([x[0], x[1], x[2], 0, 0, 1]); }
                }
                let _ = sock.send_to(&b, to);
            }
        }
        self.was_black = black;
        self.sent = Instant::now();
    }
}

impl Device for Net {
    fn info(&self) -> &Info { &self.info }
    fn info_mut(&mut self) -> &mut Info { &mut self.info }
    fn set_direct(&mut self) {
        match self.k {
            K::Lifx => {
                let pkt = lifx(21, false, 0, &65535u16.to_le_bytes());
                if let Some(s) = &self.sock { let _ = s.send_to(&pkt, SocketAddr::new(IpAddr::V4(self.ip), 56700)); }
            }
            K::Nanoleaf => {
                let v = if self.v1 { "v1" } else { "v2" };
                let body = json!({ "write": { "command": "display", "animType": "extControl", "extControlVersion": v } }).to_string();
                let r = http(self.ip, 16021, "PUT", &format!("/api/v1/{}/effects", self.path), &body, 1500);
                self.stream = if self.v1 {
                    r.and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|j| Some(SocketAddr::new(j["streamControlIpAddr"].as_str()?.parse().ok()?, j["streamControlPort"].as_u64()? as u16)))
                } else { Some(SocketAddr::new(IpAddr::V4(self.ip), 60222)) };
            }
            K::Govee if self.segments => {
                self.send_json(4003, &json!({ "msg": { "cmd": "turn", "data": { "value": 1 } } }));
                self.send_json(4003, &json!({ "msg": { "cmd": "razer", "data": { "pt": base64(&[0xBB, 0x00, 0x01, 0xB1, 0x01, 0x0A]) } } }));
            }
            _ => {}
        }
        self.was_black = true;
        self.last = None;
    }
    fn set_colors(&mut self, colors: &[Rgb]) {
        if self.last.as_deref() == Some(colors) { return; }
        self.push(colors);
        self.last = Some(colors.to_vec());
    }
    fn idle(&mut self) {
        // WLED returns to its own effect, and Govee ends its stream, when nothing arrives for a few seconds
        let keep = matches!(self.k, K::Wled) || (self.k == K::Govee && self.segments);
        if keep && self.sent.elapsed() > Duration::from_millis(1000) { if let Some(l) = self.last.clone() { self.push(&l); } }
    }
    fn close(&mut self) {
        if self.k == K::Govee && self.segments {
            self.send_json(4003, &json!({ "msg": { "cmd": "razer", "data": { "pt": base64(&[0xBB, 0x00, 0x01, 0xB1, 0x00, 0x0B]) } } }));
        }
    }
}

pub fn detect(ctx: &Ctx) -> Vec<Detected> {
    let Some(cfg) = &ctx.net else { return vec![] };
    let hosts = &cfg.hosts;
    let manual: Vec<Ipv4Addr> = hosts.iter().filter_map(|h| h.trim().parse().ok()).collect();
    let bad: Vec<&String> = hosts.iter().filter(|h| !h.trim().is_empty() && h.trim().parse::<Ipv4Addr>().is_err()).collect();
    let mut out: Vec<Detected> = bad.iter().map(|h| Detected::Err(format!("Network lights: \"{h}\" is not an IPv4 address"))).collect();
    let mut seen = vec![];
    for f in discover(&manual) {
        if seen.contains(&(f.k as u8, f.ip)) { continue; }
        seen.push((f.k as u8, f.ip));
        let (vendor, frame, kind) = match f.k {
            K::Wled => ("WLED", 33, "LED Strip"),
            K::Wiz => ("WiZ", 100, "Light"),
            K::Lifx => ("LIFX", 50, "Light"),
            K::Yeelight => ("Yeelight", 1000, "Light"),
            K::Govee => ("Govee", if GOVEE_SEGMENTS.iter().any(|g| g.0 == f.extra) { 50 } else { 100 }, "Light"),
            K::Elgato => ("Elgato", 100, "LED Strip"),
            K::Hue | K::Nanoleaf => continue,
        };
        let segments = f.k == K::Govee && f.leds > 1;
        let zone = if f.leds > 1 { Zone::fixed("LEDs", 1, f.leds) } else { Zone::fixed("Light", 0, 1) };
        out.push(Detected::Ok(Box::new(Net {
            k: f.k, ip: f.ip, sock: udp(), last: None, sent: Instant::now(), seq: 0, segments, was_black: true, path: String::new(), panels: vec![], stream: None, v1: false,
            info: Info {
                name: f.name.clone(), vendor: vendor.into(), kind: kind.into(), description: format!("{vendor} network light"),
                location: format!("IP: {}", f.ip), serial: String::new(), zones: vec![zone], modes: vec![Mode::direct(-1)], min_frame_ms: frame, ..Default::default()
            },
        })));
    }
    for p in &cfg.paired { out.extend(paired(p)); }
    out
}

fn paired(p: &super::Paired) -> Vec<Detected> {
    let Ok(ip) = p.ip.parse::<Ipv4Addr>() else { return vec![] };
    let mut out = vec![];
    match p.kind.as_str() {
        "hue" => {
            let Some(body) = http(ip, 80, "GET", &format!("/api/{}/lights", p.token), "", 2000) else { return vec![Detected::Err(format!("Philips Hue bridge at {ip} did not answer"))] };
            let Ok(Value::Object(lights)) = serde_json::from_str::<Value>(&body) else { return vec![Detected::Err(format!("Philips Hue bridge at {ip}: pairing is no longer valid, pair it again in Settings"))] };
            let colour: Vec<_> = lights.iter().filter(|(_, l)| l["state"].get("xy").is_some()).collect();
            let frame = (colour.len() as u64 * 100).max(100);
            for (id, l) in colour {
                let name = l["name"].as_str().unwrap_or("Hue light").to_string();
                out.push(Detected::Ok(Box::new(Net { path: format!("{}/lights/{id}", p.token), info: Info {
                    name: name.clone(), vendor: "Philips Hue".into(), kind: "Light".into(), description: format!("Philips Hue {}", l["type"].as_str().unwrap_or("light")),
                    location: format!("IP: {ip} (light {id})"), serial: l["uniqueid"].as_str().unwrap_or("").into(), zones: vec![Zone::fixed("Light", 0, 1)], modes: vec![Mode::direct(-1)], min_frame_ms: frame, ..Default::default()
                }, ..blank(ip, K::Hue) })));
            }
        }
        "nanoleaf" => {
            let Some(body) = http(ip, 16021, "GET", &format!("/api/v1/{}/", p.token), "", 2000) else { return vec![Detected::Err(format!("Nanoleaf at {ip} did not answer or its pairing is no longer valid"))] };
            let Ok(v) = serde_json::from_str::<Value>(&body) else { return vec![] };
            let mut pos: Vec<(i64, i64, u16)> = v["panelLayout"]["layout"]["positionData"].as_array().map(|a| a.iter().filter_map(|x| Some((x["x"].as_i64()?, x["y"].as_i64()?, x["panelId"].as_u64()? as u16))).collect()).unwrap_or_default();
            pos.sort();
            let panels: Vec<u16> = pos.iter().map(|p| p.2).collect();
            if panels.is_empty() { return vec![]; }
            let name = v["name"].as_str().unwrap_or("Nanoleaf").to_string();
            let n = panels.len();
            out.push(Detected::Ok(Box::new(Net { path: p.token.clone(), sock: udp(), panels, v1: v["model"] == "NL22", info: Info {
                name: name.clone(), vendor: "Nanoleaf".into(), kind: "Light".into(), description: format!("Nanoleaf {}", v["model"].as_str().unwrap_or("")),
                location: format!("IP: {ip}"), serial: v["serialNo"].as_str().unwrap_or("").into(), zones: vec![Zone::fixed("Panels (left to right)", 1, n)], modes: vec![Mode::direct(-1)], min_frame_ms: 50, ..Default::default()
            }, ..blank(ip, K::Nanoleaf) })));
        }
        _ => {}
    }
    out
}
fn blank(ip: Ipv4Addr, k: K) -> Net { Net { k, ip, sock: None, last: None, sent: Instant::now(), seq: 0, segments: false, was_black: true, path: String::new(), panels: vec![], stream: None, v1: false, info: Info::default() } }

/// Looks for Hue bridges and Nanoleaf controllers and asks each one that is not paired yet for a token.
/// Works only while the bridge's link button was just pressed, or the Nanoleaf power button held for 5-7 s.
pub fn pair(hosts: &[String], known: &[super::Paired]) -> (Vec<super::Paired>, Vec<String>) {
    let manual: Vec<Ipv4Addr> = hosts.iter().filter_map(|h| h.trim().parse().ok()).collect();
    let Some(sock) = udp() else { return (vec![], vec!["The network could not be used".into()]) };
    for svc in ["_hue._tcp.local", "_nanoleafapi._tcp.local"] { let _ = sock.send_to(&mdns_query(svc), "224.0.0.251:5353"); }
    let mut hue: Vec<Ipv4Addr> = vec![];
    let mut leaf: Vec<Ipv4Addr> = vec![];
    for (ip, p) in collect(&sock, Instant::now() + LISTEN) {
        if contains(&p, b"_hue") && !hue.contains(&ip) { hue.push(ip); }
        if contains(&p, b"_nanoleafapi") && !leaf.contains(&ip) { leaf.push(ip); }
    }
    for ip in manual {
        if hue.contains(&ip) || leaf.contains(&ip) { continue; }
        if http(ip, 80, "GET", "/api/config", "", 800).is_some_and(|b| b.contains("bridgeid")) { hue.push(ip); }
        else if TcpStream::connect_timeout(&SocketAddr::new(IpAddr::V4(ip), 16021), Duration::from_millis(500)).is_ok() { leaf.push(ip); }
    }
    let mut new = vec![];
    let mut msgs = vec![];
    let is_known = |ip: &Ipv4Addr| known.iter().any(|k| k.ip == ip.to_string());
    for ip in hue.into_iter().filter(|ip| !is_known(ip)) {
        let r = http(ip, 80, "POST", "/api", r#"{"devicetype":"sir_rgb_commander#pc"}"#, 2000).and_then(|b| serde_json::from_str::<Value>(&b).ok());
        match r.as_ref().and_then(|v| v[0]["success"]["username"].as_str()) {
            Some(u) => { new.push(super::Paired { ip: ip.to_string(), kind: "hue".into(), token: u.to_string() }); msgs.push(format!("Paired the Philips Hue bridge at {ip}")); }
            None => msgs.push(format!("Hue bridge at {ip}: press the round link button on the bridge, then click Pair again within 30 seconds")),
        }
    }
    for ip in leaf.into_iter().filter(|ip| !is_known(ip)) {
        let r = http(ip, 16021, "POST", "/api/v1/new", "", 2000).and_then(|b| serde_json::from_str::<Value>(&b).ok());
        match r.as_ref().and_then(|v| v["auth_token"].as_str()) {
            Some(t) => { new.push(super::Paired { ip: ip.to_string(), kind: "nanoleaf".into(), token: t.to_string() }); msgs.push(format!("Paired the Nanoleaf at {ip}")); }
            None => msgs.push(format!("Nanoleaf at {ip}: hold its power button for 5-7 seconds until the lights flash, then click Pair again within 30 seconds")),
        }
    }
    if msgs.is_empty() { msgs.push(if known.is_empty() { "No Philips Hue bridge or Nanoleaf was found on the network".into() } else { "Everything found is already paired".into() }); }
    (new, msgs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(&[0xBB, 0x00, 0x01, 0xB1, 0x01, 0x0A]), "uwABsQEK");
        assert_eq!(base64(b"ab"), "YWI=");
    }
    #[test]
    fn lifx_header_layout() {
        let p = lifx(2, true, 0, &[]);
        assert_eq!(p.len(), 36);
        assert_eq!(&p[0..4], &[36, 0, 0x00, 0x34]);
        assert_eq!(lifx_type(&p), 2);
    }
}

#[cfg(test)]
mod live {
    /// Sends the discovery queries on the local network and prints what answers. Run with --ignored.
    #[test]
    #[ignore]
    fn discover_local_network() {
        for f in super::discover(&[]) { println!("found {:?} {} {} leds={} {}", f.k, f.ip, f.name, f.leds, f.extra); }
    }
}
