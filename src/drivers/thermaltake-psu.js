// Thermaltake Toughpower iRGB PLUS / DPS G digital PSUs (USB 264A:2329, the PSU's mini-USB link).
// Lighting: the fan ring's 12 addressable LEDs, set by streaming frames like the TT RGB PLUS app does:
//   OUT  30 42 18 + 12 x (G, R, B)    (0x18 = per-LED mode)      IN  30 42 fc / fe (ack)
// Layout and the G,R,B order were confirmed LED by LED on the user's iRGB PLUS 1050W.
'use strict';
const HID = require('node-hid');
const { RGBDevice, mode, MODE_FLAG, COLOR_MODE } = require('./base');

const VID = 0x264A, PIDS = [0x2329];
const LEDS = 12;
const MODELS = { 'TPI-1050F2FDP': 'Toughpower iRGB PLUS 1050W Platinum' };

class TTPsu extends RGBDevice {
  constructor(info, settings) {
    super();
    this.dev = new HID.HID(info.path);
    // Another app may be polling the PSU's telemetry on the same link, so skip replies that aren't ours.
    let r = this._tx([0xFE, 0x31]);
    for (let i = 0; i < 5 && r && r[0] !== 0xFE; i++) r = this.dev.readTimeout(200);
    if (!r || r[0] !== 0xFE || r[1] !== 0x31) throw new Error('PSU did not answer the model request');
    const model = Buffer.from(r.slice(2)).toString('latin1').replace(/\0[\s\S]*$/, '').trim();
    this.name = 'Thermaltake ' + (MODELS[model] || model || 'Toughpower PSU');
    this.vendor = 'Thermaltake'; this.type = 'Power supply';
    this.description = 'Thermaltake digital PSU (fan LEDs)';
    this.version = model;
    this.location = `HID: ${info.path}`;
    // The PSU keeps the last colours without refreshing (tested), and the same USB link carries its sensor
    // readings for monitoring apps, so only send when the colours change, at most 10 times a second.
    this.minFrameMs = 100;
    this.last = null;
    this.zones = [{ name: 'PSU Fan', type: 1, ledsCount: LEDS, ledsMin: LEDS, ledsMax: LEDS }];
    this.modes = [mode('Direct', 0x18, { flags: MODE_FLAG.PER_LED, colorMode: COLOR_MODE.PER_LED })];
  }

  _tx(bytes, wait = 300) {
    const a = new Array(65).fill(0);
    bytes.forEach((v, i) => { a[i + 1] = v; });
    this.dev.write(a);
    const r = this.dev.readTimeout(wait);
    return r && r.length ? r : null;
  }

  setDirect() { this.last = null; }
  setColors(colors) {
    const key = JSON.stringify(colors.slice(0, LEDS));
    if (key === this.last) return;
    this.last = key;
    const b = [0x30, 0x42, 0x18];
    for (let i = 0; i < LEDS; i++) { const [r, g, bl] = colors[i] || [0, 0, 0]; b.push(g, r, bl); }
    // fire and forget: drain old replies first instead of blocking on the ack
    while (this.dev.readTimeout(0).length) { /* drop */ }
    const a = new Array(65).fill(0); b.forEach((v, i) => { a[i + 1] = v; });
    this.dev.write(a);
  }
  setHardwareMode() {}
  close() { try { this.dev.close(); } catch { /* ignore */ } }
}

function detect(settings) {
  const out = [];
  for (const d of HID.devices()) {
    if (d.vendorId !== VID || !PIDS.includes(d.productId) || d.usagePage !== 0xFF00) continue;
    try { out.push(new TTPsu(d, settings)); } catch (e) { out.push({ error: `Thermaltake PSU: ${e.message}` }); }
  }
  return out;
}

module.exports = { detect, name: 'Thermaltake PSU' };
