// ASUS ROG Aura keyboards over USB (interface 1, usage page 0xFF00).
// Per-key direct packets as documented by OpenRGB's AsusAuraKeyboardController:
//   00 C0 81 <count> 00  then <count> x (key, R, G, B), at most 15 keys per 65-byte packet.
// Key codes are column * 8 + row. The keys are driven as columns, so effects sweep across the board.
'use strict';
const HID = require('node-hid');
const { RGBDevice, mode, MODE_FLAG, COLOR_MODE } = require('./base');

const VID = 0x0B05;
// Every key code each model has (ANSI and ISO layouts merged; codes a board lacks are ignored by it).
const SCOPE_II_96 = [0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 24, 25, 26, 27, 28, 32, 33, 34, 35, 36, 40, 41, 42, 43, 44, 45,
  48, 49, 50, 51, 52, 53, 56, 57, 58, 59, 60, 61, 64, 65, 66, 67, 68, 72, 73, 74, 75, 76, 80, 81, 82, 83, 84, 85, 88, 89, 90, 91, 92, 93,
  96, 97, 98, 99, 100, 101, 104, 105, 106, 107, 109, 112, 116, 117, 120, 121, 122, 123, 124, 125, 128, 129, 130, 131, 132, 133,
  137, 138, 139, 140, 141, 145, 146, 148];
const MODELS = {
  0x1AAE: { name: 'ASUS ROG Strix Scope II 96 Wireless', keys: SCOPE_II_96 },
};

class AuraKeyboard extends RGBDevice {
  constructor(info, model) {
    super();
    this.dev = new HID.HID(info.path);
    this.name = model.name; this.vendor = 'ASUS'; this.type = 'Keyboard';
    this.description = 'ASUS Aura USB keyboard (wired / USB cable connection)';
    this.location = `HID: ${info.path}`;
    this.serial = (info.serialNumber || '').slice(0, 12); // the Scope II 96 pads its serial with garbage
    this.keys = model.keys;
    this.cols = [...new Set(this.keys.map(k => k >> 3))].sort((a, b) => a - b);
    this.zones = [{ name: 'Keys (columns)', type: 1, ledsCount: this.cols.length, ledsMin: this.cols.length, ledsMax: this.cols.length }];
    this.modes = [mode('Direct', -1, { flags: MODE_FLAG.PER_LED, colorMode: COLOR_MODE.PER_LED })];
    this.minFrameMs = 40;
    this.lastKey = '';
  }

  _drain() { for (let i = 0; i < 16; i++) { const r = this.dev.readTimeout(0); if (!r || !r.length) break; } }

  setColors(colors) {
    const key = JSON.stringify(colors.slice(0, this.cols.length));
    if (key === this.lastKey) return;
    this.lastKey = key;
    const colorOf = {};
    this.cols.forEach((c, i) => { colorOf[c] = colors[i] || [0, 0, 0]; });
    for (let o = 0; o < this.keys.length; o += 15) {
      const chunk = this.keys.slice(o, o + 15);
      const b = new Array(65).fill(0);
      b[0] = 0x00; b[1] = 0xC0; b[2] = 0x81; b[3] = chunk.length; b[4] = 0x00;
      chunk.forEach((k, j) => { const c = colorOf[k >> 3]; b[5 + j * 4] = k; b[6 + j * 4] = c[0]; b[7 + j * 4] = c[1]; b[8 + j * 4] = c[2]; });
      this._drain();
      this.dev.write(b);
      this.dev.readTimeout(20); // the keyboard acknowledges each packet
    }
  }
  setDirect() { this.lastKey = ''; }
  close() { try { this.dev.close(); } catch { /* ignore */ } }
}

function detect() {
  const out = [];
  const seen = new Set();
  for (const d of HID.devices()) {
    const m = d.vendorId === VID && MODELS[d.productId];
    if (!m || d.usagePage !== 0xFF00 || (d.interface !== undefined && d.interface !== 1) || seen.has(d.productId)) continue;
    seen.add(d.productId);
    try { out.push(new AuraKeyboard(d, m)); } catch (e) { out.push({ error: `${m.name}: ${e.message}` }); }
  }
  return out;
}

module.exports = { detect, name: 'ASUS Aura keyboard' };
