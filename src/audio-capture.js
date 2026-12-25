// Native audio capture (WASAPI) running in a worker thread.
// Can listen to ANY playback device (loopback: what that device is playing) or any recording device
// (mic, line-in, "What U Hear"), then turns the sound into 16 bands + bass/mid/treble/level + beats.
// Nothing is recorded or stored: samples are analysed in memory and dropped.
'use strict';
const { parentPort, isMainThread } = require('worker_threads');
const koffi = require('koffi');

// ---------------------------------------------------------------- minimal COM plumbing
const ole32 = koffi.load('ole32.dll');
const GUID = koffi.struct('SIR_GUID', { d1: 'uint32', d2: 'uint16', d3: 'uint16', d4: koffi.array('uint8', 8) });
const PROPKEY = koffi.struct('SIR_PROPKEY', { fmtid: GUID, pid: 'uint32' });
const CoInitializeEx = ole32.func('long __stdcall CoInitializeEx(void *res, uint32_t flags)');
const CoCreateInstance = ole32.func('long __stdcall CoCreateInstance(SIR_GUID *clsid, void *outer, uint32_t ctx, SIR_GUID *iid, _Out_ void **out)');
const CoTaskMemFree = ole32.func('void __stdcall CoTaskMemFree(void *p)');
const lstrlenW = koffi.load('kernel32.dll').func('int __stdcall lstrlenW(void *s)');
// koffi's str16 decode crashes on raw addresses here, so read UTF-16 strings by length.
function wstr(p) { const n = lstrlenW(p); return n > 0 ? String.fromCharCode(...koffi.decode(p, koffi.array('uint16_t', n, 'Typed'))) : ''; }

function guid(s) {
  const h = s.replace(/[{}-]/g, '');
  const b = [];
  for (let i = 16; i < 32; i += 2) b.push(parseInt(h.slice(i, i + 2), 16));
  return { d1: parseInt(h.slice(0, 8), 16), d2: parseInt(h.slice(8, 12), 16), d3: parseInt(h.slice(12, 16), 16), d4: b };
}
const CLSID_MMDeviceEnumerator = guid('BCDE0395-E52F-467C-8E3D-C4579291692E');
const IID_IMMDeviceEnumerator = guid('A95664D2-9614-4F35-A746-DE8DB63617E6');
const IID_IAudioClient = guid('1CB9AD4C-DBFA-4C32-B178-C2F568A703B2');
const IID_IAudioCaptureClient = guid('C8ADBD64-E71E-48A0-A4DE-185C395CD317');
const PKEY_FriendlyName = { fmtid: guid('A45C254E-DF1C-4EFD-8020-67D146A850E0'), pid: 14 };

const P = {
  EnumAudioEndpoints: koffi.proto('long __stdcall SIR_Enum(void *self, int flow, uint32_t mask, _Out_ void **col)'),
  GetDefaultAudioEndpoint: koffi.proto('long __stdcall SIR_Def(void *self, int flow, int role, _Out_ void **dev)'),
  GetDevice: koffi.proto('long __stdcall SIR_GetDev(void *self, str16 id, _Out_ void **dev)'),
  GetCount: koffi.proto('long __stdcall SIR_Count(void *self, _Out_ uint32_t *n)'),
  Item: koffi.proto('long __stdcall SIR_Item(void *self, uint32_t i, _Out_ void **dev)'),
  Activate: koffi.proto('long __stdcall SIR_Act(void *self, SIR_GUID *iid, uint32_t ctx, void *params, _Out_ void **out)'),
  OpenPropertyStore: koffi.proto('long __stdcall SIR_Props(void *self, uint32_t access, _Out_ void **store)'),
  GetId: koffi.proto('long __stdcall SIR_GetId(void *self, _Out_ void **id)'),
  GetValue: koffi.proto('long __stdcall SIR_GetVal(void *self, SIR_PROPKEY *key, void *pv)'),
  Initialize: koffi.proto('long __stdcall SIR_Init(void *self, int mode, uint32_t flags, int64_t dur, int64_t period, void *fmt, void *session)'),
  GetMixFormat: koffi.proto('long __stdcall SIR_Mix(void *self, _Out_ void **fmt)'),
  Start: koffi.proto('long __stdcall SIR_Start(void *self)'),
  Stop: koffi.proto('long __stdcall SIR_Stop(void *self)'),
  GetService: koffi.proto('long __stdcall SIR_Svc(void *self, SIR_GUID *iid, _Out_ void **out)'),
  GetBuffer: koffi.proto('long __stdcall SIR_GetBuf(void *self, _Out_ void **data, _Out_ uint32_t *frames, _Out_ uint32_t *flags, void *pos, void *qpc)'),
  ReleaseBuffer: koffi.proto('long __stdcall SIR_RelBuf(void *self, uint32_t frames)'),
  GetNextPacketSize: koffi.proto('long __stdcall SIR_Next(void *self, _Out_ uint32_t *n)'),
  Release: koffi.proto('uint32_t __stdcall SIR_Release(void *self)'),
};
function vcall(obj, idx, proto, ...args) {
  const vt = koffi.decode(obj, 'void *');
  const fn = koffi.decode(vt, koffi.array('void *', idx + 1))[idx];
  return koffi.call(fn, proto, obj, ...args);
}
const check = (hr, what) => { if (hr < 0) throw new Error(`${what} failed (0x${(hr >>> 0).toString(16)})`); };
const release = o => { if (o) try { vcall(o, 2, P.Release); } catch { /* ignore */ } };

let enumerator = null;
function init() {
  if (enumerator) return;
  CoInitializeEx(null, 0); // COINIT_MULTITHREADED
  const out = [null];
  check(CoCreateInstance(CLSID_MMDeviceEnumerator, null, 23, IID_IMMDeviceEnumerator, out), 'CoCreateInstance');
  enumerator = out[0];
}

function deviceInfo(dev) {
  const idp = [null];
  check(vcall(dev, 5, P.GetId, idp), 'GetId');
  const id = wstr(idp[0]); CoTaskMemFree(idp[0]);
  let name = id;
  const st = [null];
  if (vcall(dev, 4, P.OpenPropertyStore, 0, st) >= 0) {
    const pv = Buffer.alloc(24);
    if (vcall(st[0], 5, P.GetValue, PKEY_FriendlyName, pv) >= 0 && pv.readUInt16LE(0) === 31 /* VT_LPWSTR */) {
      const p = koffi.decode(pv.subarray(8), 'void *');
      if (p) { name = wstr(p); CoTaskMemFree(p); }
    }
    release(st[0]);
  }
  return { id, name };
}

function listDevices() {
  init();
  const res = { outputs: [], inputs: [], defaultOutput: null, defaultInput: null };
  for (const [flow, key] of [[0, 'outputs'], [1, 'inputs']]) {
    const col = [null];
    check(vcall(enumerator, 3, P.EnumAudioEndpoints, flow, 1, col), 'EnumAudioEndpoints');
    const n = [0]; vcall(col[0], 3, P.GetCount, n);
    for (let i = 0; i < n[0]; i++) { const d = [null]; if (vcall(col[0], 4, P.Item, i, d) >= 0) { res[key].push(deviceInfo(d[0])); release(d[0]); } }
    release(col[0]);
    const def = [null];
    if (vcall(enumerator, 4, P.GetDefaultAudioEndpoint, flow, 1 /* eMultimedia */, def) >= 0) { res[flow ? 'defaultInput' : 'defaultOutput'] = deviceInfo(def[0]).id; release(def[0]); }
  }
  return res;
}

// ---------------------------------------------------------------- capture
let cap = null; // { client, capture, dev, channels, rate, float, bits }
function openDevice(spec) {
  init();
  const loopback = !spec.startsWith('in:');
  const dev = [null];
  if (spec === 'default-output') check(vcall(enumerator, 4, P.GetDefaultAudioEndpoint, 0, 1, dev), 'GetDefaultAudioEndpoint');
  else check(vcall(enumerator, 5, P.GetDevice, spec.slice(spec.indexOf(':') + 1), dev), 'GetDevice');
  const client = [null];
  check(vcall(dev[0], 3, P.Activate, IID_IAudioClient, 23, null, client), 'Activate');
  const fmtp = [null];
  check(vcall(client[0], 8, P.GetMixFormat, fmtp), 'GetMixFormat');
  const fmt = Buffer.from(koffi.decode(fmtp[0], koffi.array('uint8', 40)));
  const tag = fmt.readUInt16LE(0), channels = fmt.readUInt16LE(2), rate = fmt.readUInt32LE(4), bits = fmt.readUInt16LE(14);
  let isFloat = tag === 3;
  if (tag === 0xFFFE) isFloat = fmt.readUInt32LE(24) === 3; // KSDATAFORMAT_SUBTYPE_IEEE_FLOAT starts with 0x00000003
  check(vcall(client[0], 3, P.Initialize, 0, loopback ? 0x00020000 : 0, 200000 /* 20 ms */, 0, fmtp[0], null), 'Initialize');
  CoTaskMemFree(fmtp[0]);
  const capture = [null];
  check(vcall(client[0], 14, P.GetService, IID_IAudioCaptureClient, capture), 'GetService');
  check(vcall(client[0], 10, P.Start), 'Start');
  return { dev: dev[0], client: client[0], capture: capture[0], channels, rate, bits, isFloat, info: deviceInfo(dev[0]), loopback };
}
function closeDevice() {
  if (!cap) return;
  try { vcall(cap.client, 11, P.Stop); } catch { /* ignore */ }
  release(cap.capture); release(cap.client); release(cap.dev);
  cap = null;
}

// ---------------------------------------------------------------- analysis (mirrors a Web Audio AnalyserNode)
const N = 2048, NB = 16;
const ring = new Float32Array(N); let ringPos = 0;
const win = new Float32Array(N).map((_, i) => 0.42 - 0.5 * Math.cos(2 * Math.PI * i / N) + 0.08 * Math.cos(4 * Math.PI * i / N));
const re = new Float32Array(N), im = new Float32Array(N), mag = new Float32Array(N / 2), db = new Float32Array(N / 2);
const rev = new Uint16Array(N);
for (let i = 0, bits = Math.log2(N); i < N; i++) { let r = 0; for (let b = 0; b < bits; b++) r |= ((i >> b) & 1) << (bits - 1 - b); rev[i] = r; }
function fft() {
  for (let i = 0; i < N; i++) { const j = rev[i]; if (j > i) { let t = re[i]; re[i] = re[j]; re[j] = t; t = im[i]; im[i] = im[j]; im[j] = t; } }
  for (let size = 2; size <= N; size <<= 1) {
    const half = size >> 1, step = -2 * Math.PI / size;
    for (let i = 0; i < N; i += size) for (let k = 0; k < half; k++) {
      const a = step * k, wr = Math.cos(a), wi = Math.sin(a), p = i + k, q = p + half;
      const tr = re[q] * wr - im[q] * wi, ti = re[q] * wi + im[q] * wr;
      re[q] = re[p] - tr; im[q] = im[p] - ti; re[p] += tr; im[p] += ti;
    }
  }
}
let gain = 1, sampleRate = 48000;
let beatId = 0, lastBeat = 0, bassAvg = 0, lvlS = 0, bassS = 0, midS = 0, trebS = 0;
const smooth = new Float32Array(NB);
function energy(fLo, fHi) {
  const hz = sampleRate / N;
  const a = Math.max(1, Math.floor(fLo / hz)), b = Math.min(N / 2 - 1, Math.ceil(fHi / hz));
  let s = 0;
  for (let i = a; i <= b; i++) s += Math.pow(10, db[i] / 20);
  return s / (b - a + 1);
}
const norm = v => Math.max(0, Math.min(1, (20 * Math.log10(v + 1e-9) + 70) / 55));
function analyse() {
  for (let i = 0; i < N; i++) { re[i] = ring[(ringPos + i) % N] * win[i] * gain; im[i] = 0; }
  fft();
  for (let i = 0; i < N / 2; i++) { const m = Math.hypot(re[i], im[i]) / N; mag[i] = 0.55 * mag[i] + 0.45 * m; db[i] = 20 * Math.log10(mag[i] + 1e-12); }
  const bands = new Array(NB);
  for (let i = 0; i < NB; i++) {
    const lo = 40 * Math.pow(16000 / 40, i / NB), hi = 40 * Math.pow(16000 / 40, (i + 1) / NB);
    const v = norm(energy(lo, hi));
    smooth[i] = v > smooth[i] ? v : smooth[i] * 0.82 + v * 0.18;
    bands[i] = smooth[i];
  }
  const bassRaw = energy(30, 150), bass = norm(bassRaw), mid = norm(energy(150, 2000)), treble = norm(energy(2000, 16000));
  const level = Math.max(bass, mid, treble * 0.9);
  const k = (prev, v) => (v > prev ? v : prev * 0.85 + v * 0.15);
  bassS = k(bassS, bass); midS = k(midS, mid); trebS = k(trebS, treble); lvlS = k(lvlS, level);
  const now = Date.now();
  if (bassRaw > bassAvg * 1.45 && bass > 0.35 && now - lastBeat > 220) { beatId++; lastBeat = now; }
  bassAvg = bassAvg * 0.93 + bassRaw * 0.07;
  return { bands, level: lvlS, bass: bassS, mid: midS, treble: trebS, beatId };
}

function pull() {
  if (!cap) return;
  const n = [0];
  for (;;) {
    if (vcall(cap.capture, 5, P.GetNextPacketSize, n) < 0 || !n[0]) break;
    const data = [null], frames = [0], flags = [0];
    if (vcall(cap.capture, 3, P.GetBuffer, data, frames, flags, null, null) < 0) break;
    const f = frames[0], ch = cap.channels;
    if (f) {
      const silent = flags[0] & 2;
      const raw = silent ? null : cap.isFloat ? koffi.decode(data[0], koffi.array('float', f * ch, 'Typed')) : cap.bits === 16 ? koffi.decode(data[0], koffi.array('int16_t', f * ch, 'Typed')) : koffi.decode(data[0], koffi.array('int32_t', f * ch, 'Typed'));
      const scale = cap.isFloat ? 1 : cap.bits === 16 ? 1 / 32768 : 1 / 2147483648;
      for (let i = 0; i < f; i++) {
        let s = 0;
        if (raw) { for (let c = 0; c < ch; c++) s += raw[i * ch + c]; s = s / ch * scale; }
        ring[ringPos] = s; ringPos = (ringPos + 1) % N;
      }
    }
    vcall(cap.capture, 4, P.ReleaseBuffer, f);
  }
}

let timer = null, current = null;
function start(spec) {
  stop();
  current = spec;
  try {
    cap = openDevice(spec);
    sampleRate = cap.rate;
    ring.fill(0); mag.fill(0);
    timer = setInterval(() => {
      try { pull(); parentPort.postMessage({ type: 'audio', data: analyse() }); }
      catch (e) { parentPort.postMessage({ type: 'state', active: false, error: e.message }); stop(); }
    }, 16);
    parentPort.postMessage({ type: 'state', active: true, device: cap.info, loopback: cap.loopback });
  } catch (e) {
    closeDevice();
    parentPort.postMessage({ type: 'state', active: false, error: e.message });
  }
}
function stop() {
  clearInterval(timer); timer = null;
  closeDevice();
  if (current !== null) parentPort.postMessage({ type: 'audio', data: { bands: new Array(NB).fill(0), level: 0, bass: 0, mid: 0, treble: 0, beatId } });
  current = null;
}

if (!isMainThread) {
  parentPort.on('message', m => {
    try {
      if (m.type === 'list') parentPort.postMessage({ type: 'list', id: m.id, data: listDevices() });
      else if (m.type === 'start') start(m.device || 'default-output');
      else if (m.type === 'stop') { stop(); parentPort.postMessage({ type: 'state', active: false }); }
      else if (m.type === 'gain') gain = Math.max(0.1, (m.gain || 100) / 100);
    } catch (e) { parentPort.postMessage({ type: 'list', id: m.id, error: e.message }); }
  });
}

if (isMainThread) module.exports = { listDevices, openDevice: s => (cap = openDevice(s)), pull: () => pull(), analyse: () => analyse(), init };
