// Worker thread that owns the devices of ONE driver (workerData.driver). Each driver gets its own
// thread so a slow bus (USB, I2C, IOCTL) never delays frames for the other devices.
'use strict';
const { parentPort, workerData } = require('worker_threads');
const { performance } = require('perf_hooks');
const { load, detectSettings } = require('./drivers');

const driver = load(workerData.driver);
let devices = [];
const pending = new Map(); // local index -> newest colors (older frames are dropped)
let timer = null;
const TRACE = !!process.env.SIRGB_TRACE; // logs per-device frame spacing (diagnostics)

function describe(d, index) {
  let start = 0;
  const zones = d.zones.map((z, i) => { const o = { index: i, name: z.name, type: z.type, ledsCount: z.ledsCount, ledsMin: z.ledsMin, ledsMax: z.ledsMax, start }; start += z.ledsCount; return o; });
  const leds = [];
  d.zones.forEach(z => { for (let i = 0; i < z.ledsCount; i++) leds.push({ name: z.ledsCount > 1 ? `${z.name} ${i + 1}` : z.name }); });
  const modes = d.modes.map((m, i) => ({ index: i, name: m.name, value: m.value, flags: m.flags, speedMin: m.speedMin, speedMax: m.speedMax, brightnessMin: m.brightnessMin, brightnessMax: m.brightnessMax, colorsMin: m.colorsMin, colorsMax: m.colorsMax, speed: m.speed, brightness: m.brightness, direction: m.direction, colorMode: m.colorMode, colors: m.colors }));
  const directMode = modes.findIndex(m => m.name === 'Direct');
  return {
    index, name: d.name, vendor: d.vendor, typeName: d.type, type: 0, description: d.description, version: d.version || '', serial: d.serial || '',
    location: d.location, zones, leds, modes, activeMode: Math.max(0, directMode), directMode, perLed: directMode >= 0, colors: leds.map(() => [0, 0, 0]),
    minFrameMs: d.minFrameMs || 0, slowDirect: !!d.slowDirect, hwAssist: !!d.hwAssist,
  };
}

function pump() {
  timer = null;
  const now = Date.now();
  let wait = Infinity;
  for (const [i, colors] of pending) {
    const d = devices[i];
    if (!d) { pending.delete(i); continue; }
    const due = (d._last || 0) + (d.minFrameMs || 0);
    if (now < due) { wait = Math.min(wait, due - now); continue; }
    pending.delete(i);
    if (TRACE && d._last) { (d._gaps = d._gaps || []).push(now - d._last); if (d._gaps.length >= 150) { const g = d._gaps.sort((a, b) => a - b); console.log(`[trace] ${d.name}: gap median ${g[75]}ms, p95 ${g[142]}ms, max ${g[149]}ms`); d._gaps = []; } }
    d._last = Date.now(); // stamp at send start so a fixed frame rate isn't pushed back by write time
    const t0 = performance.now();
    try { d.setColors(colors); } catch (e) { parentPort.postMessage({ type: 'error', index: i, message: e.message }); }
    d._sends = (d._sends || 0) + 1; d._ms = (d._ms || 0) + performance.now() - t0;
  }
  if (pending.size) timer = setTimeout(pump, Number.isFinite(wait) ? Math.max(1, wait) : 1);
  parentPort.postMessage({ type: 'idle', busy: [...pending.keys()] });
}
// Diagnostics: every 10 s report how busy this driver thread was and how many updates each device got.
let elu = performance.eventLoopUtilization();
setInterval(() => {
  const e = performance.eventLoopUtilization(elu); elu = performance.eventLoopUtilization();
  parentPort.postMessage({ type: 'stats', util: +e.utilization.toFixed(4), devices: (devices || []).filter(Boolean).map(d => ({ name: d.name, sends: d._sends || 0, ms: Math.round(d._ms || 0) })) });
  (devices || []).forEach(d => { if (d) { d._sends = 0; d._ms = 0; } });
}, 10000).unref();
const schedule = () => { if (!timer) timer = setTimeout(pump, 0); };

function reply(id, data) { parentPort.postMessage({ type: 'reply', id, data }); }
function closeAll() { devices.forEach(d => { try { d.close(); } catch { /* ignore */ } }); devices = []; }

parentPort.on('message', msg => {
  try {
    switch (msg.type) {
      case 'detect': {
        closeAll(); pending.clear();
        const out = driver.detect(detectSettings(msg.settings));
        devices = out.filter(r => !r.error);
        reply(msg.id, { devices: devices.map(describe), errors: out.filter(r => r.error).map(r => r.error) });
        break;
      }
      case 'list': reply(msg.id, devices.map(describe)); break;
      case 'frame': pending.set(msg.index, msg.colors); schedule(); break;
      case 'direct': { const d = devices[msg.index]; if (d) d.setDirect(); reply(msg.id, true); break; }
      case 'mode': {
        const d = devices[msg.index]; pending.delete(msg.index);
        const m = d && d.modes.find(x => x.name === msg.mode.name);
        if (m) d.setHardwareMode(m, msg.opts || {});
        reply(msg.id, !!m); break;
      }
      case 'resize': { const d = devices[msg.index]; reply(msg.id, d ? d.resizeZone(msg.zone, msg.count) : false); break; }
      case 'close':
        for (const [i, colors] of pending) { try { devices[i] && devices[i].setColors(colors); } catch { /* ignore */ } }
        pending.clear(); closeAll();
        reply(msg.id, true); break;
      default: reply(msg.id, null);
    }
  } catch (e) {
    parentPort.postMessage({ type: 'reply', id: msg.id, error: e.message });
  }
});
