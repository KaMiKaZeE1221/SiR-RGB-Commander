//! Native audio capture (WASAPI) on its own thread. Listens to any playback device (loopback) or any
//! recording device, and turns the sound into 16 bands + bass/mid/treble/level + beats.
//! Nothing is recorded or stored: samples are analysed in memory and dropped.

use crate::effects::Audio;
use serde_json::{json, Value};
use std::f32::consts::PI;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

pub enum Cmd { Start(String), Stop, Gain(f32) }
pub enum Event { Audio(Audio), State(Value) }

fn init_com() { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } }
fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } }

fn device_info(dev: &IMMDevice) -> (String, String) {
    unsafe {
        let id = dev.GetId().map(|p: PWSTR| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }).unwrap_or_default();
        let mut name = id.clone();
        if let Ok(store) = dev.OpenPropertyStore(STGM_READ) {
            if let Ok(v) = store.GetValue(&PKEY_Device_FriendlyName) { let s = v.to_string(); if !s.is_empty() { name = s; } }
        }
        (id, name)
    }
}

pub fn list_devices() -> Value {
    init_com();
    let r = (|| -> windows::core::Result<Value> {
        let e = enumerator()?;
        let mut res = json!({ "outputs": [], "inputs": [], "defaultOutput": null, "defaultInput": null });
        for (flow, key, def) in [(eRender, "outputs", "defaultOutput"), (eCapture, "inputs", "defaultInput")] {
            unsafe {
                let col = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
                let mut list = vec![];
                for i in 0..col.GetCount()? { if let Ok(d) = col.Item(i) { let (id, name) = device_info(&d); list.push(json!({ "id": id, "name": name })); } }
                res[key] = json!(list);
                if let Ok(d) = e.GetDefaultAudioEndpoint(flow, eMultimedia) { res[def] = json!(device_info(&d).0); }
            }
        }
        Ok(res)
    })();
    r.unwrap_or_else(|e| json!({ "error": e.message() }))
}

struct Capture { client: IAudioClient, capture: IAudioCaptureClient, channels: usize, rate: u32, float: bool, bits: u16, info: (String, String), loopback: bool }

fn open(spec: &str) -> windows::core::Result<Capture> {
    let e = enumerator()?;
    let loopback = !spec.starts_with("in:");
    unsafe {
        let dev = if spec == "default-output" { e.GetDefaultAudioEndpoint(eRender, eMultimedia)? } else { e.GetDevice(&HSTRING::from(&spec[spec.find(':').map(|i| i + 1).unwrap_or(0)..]))? };
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let fmt = client.GetMixFormat()?;
        let f = &*fmt;
        let (tag, channels, rate, bits) = (f.wFormatTag, f.nChannels as usize, f.nSamplesPerSec, f.wBitsPerSample);
        let mut float = tag == 3;
        if tag == 0xFFFE { float = *(fmt as *const u8).add(24).cast::<u32>() == 3; } // KSDATAFORMAT_SUBTYPE_IEEE_FLOAT starts with 3
        let r = client.Initialize(AUDCLNT_SHAREMODE_SHARED, if loopback { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 }, 200_000, 0, fmt, None);
        CoTaskMemFree(Some(fmt as _));
        r?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        Ok(Capture { client, capture, channels, rate, float, bits, info: device_info(&dev), loopback })
    }
}

// ---------------------------------------------------------------- analysis (mirrors a Web Audio AnalyserNode)
const N: usize = 2048;
const NB: usize = 16;

struct Analyser {
    ring: Vec<f32>, pos: usize, win: Vec<f32>, re: Vec<f32>, im: Vec<f32>, mag: Vec<f32>, db: Vec<f32>, rev: Vec<usize>,
    gain: f32, rate: f32, beat_id: u64, last_beat: Instant, bass_avg: f32, lvl: f32, bass: f32, mid: f32, treb: f32, smooth: [f32; NB],
}

impl Analyser {
    fn new() -> Self {
        let bits = (N as f32).log2() as usize;
        Analyser {
            ring: vec![0.0; N], pos: 0,
            win: (0..N).map(|i| 0.42 - 0.5 * (2.0 * PI * i as f32 / N as f32).cos() + 0.08 * (4.0 * PI * i as f32 / N as f32).cos()).collect(),
            re: vec![0.0; N], im: vec![0.0; N], mag: vec![0.0; N / 2], db: vec![0.0; N / 2],
            rev: (0..N).map(|i| { let mut r = 0; for b in 0..bits { r |= ((i >> b) & 1) << (bits - 1 - b); } r }).collect(),
            gain: 1.0, rate: 48000.0, beat_id: 0, last_beat: Instant::now() - Duration::from_secs(1), bass_avg: 0.0, lvl: 0.0, bass: 0.0, mid: 0.0, treb: 0.0, smooth: [0.0; NB],
        }
    }
    fn fft(&mut self) {
        for i in 0..N { let j = self.rev[i]; if j > i { self.re.swap(i, j); self.im.swap(i, j); } }
        let mut size = 2;
        while size <= N {
            let half = size >> 1; let step = -2.0 * std::f64::consts::PI / size as f64;
            for k in 0..half {
                let a = step * k as f64; let (wr, wi) = (a.cos() as f32, a.sin() as f32);
                let mut i = 0;
                while i < N {
                    let (p, q) = (i + k, i + k + half);
                    let tr = self.re[q] * wr - self.im[q] * wi; let ti = self.re[q] * wi + self.im[q] * wr;
                    self.re[q] = self.re[p] - tr; self.im[q] = self.im[p] - ti; self.re[p] += tr; self.im[p] += ti;
                    i += size;
                }
            }
            size <<= 1;
        }
    }
    fn energy(&self, lo: f32, hi: f32) -> f32 {
        let hz = self.rate / N as f32;
        let a = ((lo / hz).floor() as usize).max(1); let b = ((hi / hz).ceil() as usize).min(N / 2 - 1);
        if b < a { return 0.0; }
        let s: f32 = (a..=b).map(|i| 10f32.powf(self.db[i] / 20.0)).sum();
        s / (b - a + 1) as f32
    }
    fn analyse(&mut self) -> Audio {
        for i in 0..N { self.re[i] = self.ring[(self.pos + i) % N] * self.win[i] * self.gain; self.im[i] = 0.0; }
        self.fft();
        for i in 0..N / 2 { let m = self.re[i].hypot(self.im[i]) / N as f32; self.mag[i] = 0.55 * self.mag[i] + 0.45 * m; self.db[i] = 20.0 * (self.mag[i] + 1e-12).log10(); }
        let norm = |v: f32| ((20.0 * (v + 1e-9).log10() + 70.0) / 55.0).clamp(0.0, 1.0);
        let mut bands = vec![0.0; NB];
        for i in 0..NB {
            let lo = 40.0 * (16000f32 / 40.0).powf(i as f32 / NB as f32); let hi = 40.0 * (16000f32 / 40.0).powf((i + 1) as f32 / NB as f32);
            let v = norm(self.energy(lo, hi));
            self.smooth[i] = if v > self.smooth[i] { v } else { self.smooth[i] * 0.82 + v * 0.18 };
            bands[i] = self.smooth[i];
        }
        let bass_raw = self.energy(30.0, 150.0);
        let (bass, mid, treble) = (norm(bass_raw), norm(self.energy(150.0, 2000.0)), norm(self.energy(2000.0, 16000.0)));
        let level = bass.max(mid).max(treble * 0.9);
        let k = |prev: f32, v: f32| if v > prev { v } else { prev * 0.85 + v * 0.15 };
        self.bass = k(self.bass, bass); self.mid = k(self.mid, mid); self.treb = k(self.treb, treble); self.lvl = k(self.lvl, level);
        if bass_raw > self.bass_avg * 1.45 && bass > 0.35 && self.last_beat.elapsed() > Duration::from_millis(220) { self.beat_id += 1; self.last_beat = Instant::now(); }
        self.bass_avg = self.bass_avg * 0.93 + bass_raw * 0.07;
        Audio { bands, level: self.lvl, bass: self.bass, mid: self.mid, treble: self.treb, beat_id: self.beat_id }
    }
    fn pull(&mut self, cap: &Capture) -> windows::core::Result<()> {
        unsafe {
            loop {
                let n = cap.capture.GetNextPacketSize()?;
                if n == 0 { break; }
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let (f, ch) = (frames as usize, cap.channels.max(1));
                let silent = flags & 2 != 0 || data.is_null();
                for i in 0..f {
                    let mut s = 0.0f32;
                    if !silent {
                        for c in 0..ch {
                            let idx = i * ch + c;
                            s += if cap.float { *(data as *const f32).add(idx) } else if cap.bits == 16 { *(data as *const i16).add(idx) as f32 / 32768.0 } else { *(data as *const i32).add(idx) as f32 / 2147483648.0 };
                        }
                        s /= ch as f32;
                    }
                    self.ring[self.pos] = s; self.pos = (self.pos + 1) % N;
                }
                cap.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

pub struct AudioCtl { tx: Sender<Cmd> }

impl AudioCtl {
    pub fn start(emit: impl FnMut(Event) + Send + 'static) -> AudioCtl {
        let (tx, rx) = channel();
        std::thread::Builder::new().name("audio".into()).spawn(move || run(rx, emit)).expect("spawn audio thread");
        AudioCtl { tx }
    }
    pub fn send(&self, c: Cmd) { let _ = self.tx.send(c); }
}

fn run(rx: Receiver<Cmd>, mut emit: impl FnMut(Event)) {
    init_com();
    let mut an = Analyser::new();
    let mut cap: Option<Capture> = None;
    let mut current: Option<String> = None;
    let stop = |cap: &mut Option<Capture>| { if let Some(c) = cap.take() { unsafe { let _ = c.client.Stop(); } } };
    loop {
        let cmd = if cap.is_some() { match rx.try_recv() { Ok(c) => Some(c), Err(TryRecvError::Empty) => None, Err(_) => return } } else { match rx.recv() { Ok(c) => Some(c), Err(_) => return } };
        match cmd {
            Some(Cmd::Gain(g)) => an.gain = g.max(0.1),
            Some(Cmd::Start(spec)) => {
                stop(&mut cap);
                current = Some(spec.clone());
                match open(&spec) {
                    Ok(c) => {
                        an.rate = c.rate as f32; an.ring.iter_mut().for_each(|x| *x = 0.0); an.mag.iter_mut().for_each(|x| *x = 0.0);
                        emit(Event::State(json!({ "type": "state", "active": true, "device": { "id": c.info.0, "name": c.info.1 }, "loopback": c.loopback })));
                        cap = Some(c);
                    }
                    Err(e) => emit(Event::State(json!({ "type": "state", "active": false, "error": e.message() }))),
                }
            }
            Some(Cmd::Stop) => {
                stop(&mut cap);
                if current.take().is_some() { emit(Event::Audio(Audio { beat_id: an.beat_id, ..Audio::default() })); }
                emit(Event::State(json!({ "type": "state", "active": false })));
            }
            None => {}
        }
        if let Some(c) = cap.as_ref() {
            match an.pull(c) {
                Ok(()) => emit(Event::Audio(an.analyse())),
                Err(e) => { emit(Event::State(json!({ "type": "state", "active": false, "error": e.message() }))); stop(&mut cap); current = None; }
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    }
}
