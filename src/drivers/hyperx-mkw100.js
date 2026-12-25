// HyperX Alloy MKW100 (USB 03F0:0B8F). Protocol decoded from NGENUITY USB captures and confirmed on the
// user's keyboard: 64-byte feature reports (no report ID) on the keyboard interface (interface 0).
// Every lighting change is one complete transaction; partial sequences are ignored by the keyboard:
//   04 e0            handshake      -> poll GET until "04 e0 .. 01"
//   04 0a .. 0f      begin          -> poll GET until "04 0a .. 01"
//   01 <rgb>         breathing colour        03            (fixed)
//   04 <rgb>         static colour           05 / 08       mode options + palette
//   9 x [80 R G B]x16                        per-key table (per-key mode only), 144 slots
//   <mode> 05 .. aa 55                       commit: 04 static, 01 breathing, 05 rainbow, 80 per-key
//   04 02            end            -> poll GET
// A transaction takes ~0.4 s and the commit probably stores the setting, so the engine only sends this
// device a new frame when the lighting actually changes (slowDirect), never a continuous stream.
'use strict';
const HID = require('node-hid');
const { RGBDevice, mode, MODE_FLAG, COLOR_MODE, sleepSync } = require('./base');

const VID = 0x03F0, PID = 0x0B8F;
const ROWS = 6, COLS = 24, SLOTS = ROWS * COLS;
const MODE = { STATIC: 0x04, BREATHING: 0x01, RAINBOW: 0x05, PERKEY: 0x80 };

const pkt = (head, tail = []) => { const a = new Array(64).fill(0); head.forEach((v, i) => { a[i] = v; }); tail.forEach((v, i) => { a[64 - tail.length + i] = v; }); return a; };

class HyperXMKW100 extends RGBDevice {
  constructor(info) {
    super();
    this.dev = new HID.HID(info.path);
    this.name = 'HyperX Alloy MKW100'; this.vendor = 'HyperX'; this.type = 'Keyboard';
    this.description = 'HyperX keyboard (per-key RGB)';
    this.location = `HID: ${info.path}`;
    this.minFrameMs = 450;
    this.slowDirect = true;  // engine: send only when the lighting changes
    this.hwAssist = true;    // engine: use the built-in animations for matching software effects
    if (!this._cmd([0x04, 0xE0])) throw new Error('keyboard did not answer the lighting handshake');
    this.zones = [{ name: 'Keys (columns)', type: 1, ledsCount: COLS, ledsMin: COLS, ledsMax: COLS }];
    const one = { colorMode: COLOR_MODE.SPECIFIC, colorsMin: 1, colorsMax: 1, colors: [[255, 0, 0]] };
    this.modes = [
      mode('Direct', MODE.PERKEY, { flags: MODE_FLAG.PER_LED, colorMode: COLOR_MODE.PER_LED }),
      mode('Static', MODE.STATIC, Object.assign({ flags: MODE_FLAG.SPECIFIC }, one)),
      mode('Breathing', MODE.BREATHING, Object.assign({ flags: MODE_FLAG.SPECIFIC }, one)),
      mode('Rainbow', MODE.RAINBOW, { flags: 0 }),
      mode('Off', 0, { flags: 0 }),
    ];
    this.last = null;
  }

  _feat(bytes) { return this.dev.sendFeatureReport([0, ...bytes]); }
  _get() { try { const r = this.dev.getFeatureReport(0, 65); return r.length === 65 ? r.slice(1) : r; } catch { return null; } }
  // send a command and wait until the keyboard reports it done
  _cmd(head) {
    this._feat(pkt(head));
    for (let i = 0; i < 60; i++) { sleepSync(5); const r = this._get(); if (r && r[0] === head[0] && r[1] === head[1] && r[3] === 1) return true; }
    return false;
  }

  _apply(modeByte, color, table) {
    const c = color || [255, 255, 255];
    const perKey = modeByte === MODE.PERKEY;
    const seq = [
      pkt([0x01, ...c], [0x05, perKey ? 0x04 : 0x03]),
      pkt([0x03], [0x05, 0x03]),
      pkt([0x04, ...c], [0x05, 0x00]),
      pkt([0x05], perKey ? [0x05, 0x03] : modeByte === MODE.RAINBOW ? [0x02, 0x05, 0x02] : [0x05, 0x05]),
      perKey ? pkt([0x08, 0xff, 0x97, 0x00, 0x00, 0x68, 0xff, 0x00, 0x68, 0xff, 0xff, 0x00, 0x9e, 0x00, 0xff, 0x67], [0x01, 0x01, 0x05, 0x05])
        : pkt([0x08, ...new Array(15).fill(0xff)], [0x01, 0x00, 0x05, 0x03]),
    ];
    if (perKey) for (let p = 0; p < SLOTS / 16; p++) { const a = []; for (let k = 0; k < 16; k++) a.push(0x80, ...table[p * 16 + k]); seq.push(a); }
    seq.push(pkt([modeByte, 0x05], [0xaa, 0x55]));
    if (!this._cmd([0x04, 0xE0])) return;
    if (!this._cmd([0x04, 0x0A, 0, 0, 0, 0, 0, 0, 0x0F])) return;
    for (const s of seq) { this._feat(s); sleepSync(15); }
    this._cmd([0x04, 0x02]);
  }

  setDirect() { this.last = null; }
  setColors(colors) {
    const key = JSON.stringify(colors);
    if (key === this.last) return;
    this.last = key;
    const table = new Array(SLOTS);
    for (let r = 0; r < ROWS; r++) for (let c = 0; c < COLS; c++) table[r * COLS + c] = (colors[c] || [0, 0, 0]).map(v => v | 0);
    this._apply(MODE.PERKEY, [0, 0, 0], table);
  }
  setHardwareMode(m, opts = {}) {
    this.last = null;
    const cols = opts.colors && opts.colors.length ? opts.colors : m.colors;
    const col = cols && cols[0] ? cols[0].map(v => v | 0) : [255, 255, 255];
    if (m.name === 'Off') this._apply(MODE.STATIC, [0, 0, 0]);
    else this._apply(m.value, col);
  }
  close() { try { this.dev.close(); } catch { /* ignore */ } }
}

function detect() {
  const out = [];
  const d = HID.devices(VID, PID).find(x => x.interface === 0 && x.usagePage === 1 && x.usage === 6);
  if (d) { try { out.push(new HyperXMKW100(d)); } catch (e) { out.push({ error: `HyperX Alloy MKW100: ${e.message}` }); } }
  return out;
}

module.exports = { detect, name: 'HyperX keyboard' };
