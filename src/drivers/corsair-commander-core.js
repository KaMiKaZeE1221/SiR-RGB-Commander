// Corsair Commander Core / Commander Core XT (USB HID, usage page 0xFF42).
// Protocol as documented by OpenRGB's CorsairCommanderCoreController:
//   command packet  : 00 08 <cmd0 cmd1> <data...>   (packet is 97, 65, 385 or 1025 bytes depending on model)
//   software mode   : 01 03 / 00 02      hardware mode: 01 03 / 00 01
//   write endpoint  : 0D 00 <ep> (open), 06 00 <len16+2> 00 00 <type> <data> (first), 07 00 <data> (more), 05 01 (close)
//   colours         : endpoint 22 00, type 12 00, RGB per LED; fan ports are padded to 34 LEDs each
// The controller falls back to its own lighting after ~15 s without data, so frames are re-sent every 5 s.
'use strict';
const HID = require('node-hid');
const { RGBDevice, mode, MODE_FLAG, COLOR_MODE } = require('./base');

const VID = 0x1B1C;
const MODELS = {
  0x0C1C: 'Corsair Commander Core', 0x0C32: 'Corsair Commander Core', 0x0C1D: 'Corsair Commander Core',
  0x0C3C: 'Corsair Commander Core', 0x0C3D: 'Corsair Commander Core', 0x0C3E: 'Corsair Commander Core',
  0x0C2A: 'Corsair Commander Core XT',
};
const XT = 0x0C2A;
const FAN_PORTS = 6, FAN_MAX = 34;

class CommanderCore extends RGBDevice {
  constructor(info) {
    super();
    this.pid = info.productId;
    this.xt = this.pid === XT;
    this.dev = new HID.HID(info.path);
    this.name = MODELS[this.pid]; this.vendor = 'Corsair'; this.type = 'LED Controller';
    this.description = 'Corsair Commander Core fan / RGB hub';
    this.location = `HID: ${info.path}`;
    this.serial = info.serialNumber || '';
    this.packet = this.pid === 0x0C32 ? 65 : this.xt ? 385 : 97;

    const v = this._cmd([0x02, 0x13], [], true);
    if (!v) throw new Error('no reply (is iCUE running? close it first)');
    this.version = `v${v[0]}.${v[1]}.${v[2]}`;
    if (this.pid === 0x0C1C && v[0] === 1) this.packet = 1025;

    // saved LED counts are applied afterwards by the engine through resizeZone()
    this.externalLeds = 0;
    this._setPorts();
    const counts = this._ledCounts();

    // zone 0: the pump head (Core) or the extra ARGB header (Core XT); zones 1-6: fan ports
    if (this.xt) this.zones.push({ name: 'RGB Header', type: 1, ledsCount: this.externalLeds, ledsMin: 0, ledsMax: 204 });
    else this.zones.push({ name: 'Pump', type: 1, ledsCount: counts[0] || 24, ledsMin: counts[0] || 24, ledsMax: counts[0] || 24 });
    const fanCounts = this.xt ? counts.slice(counts.length > FAN_PORTS ? 1 : 0) : counts.slice(1);
    for (let i = 0; i < FAN_PORTS; i++) {
      const n = Math.min(FAN_MAX, fanCounts[i] || 0);
      this.zones.push({ name: `Fan Port ${i + 1}`, type: 1, ledsCount: n, ledsMin: 0, ledsMax: FAN_MAX });
    }
    this.modes = [mode('Direct', -1, { flags: MODE_FLAG.PER_LED, colorMode: COLOR_MODE.PER_LED })];
    this.minFrameMs = 33;
    this.last = null; this.lastSent = 0;
    this.keepalive = setInterval(() => { if (this.last && Date.now() - this.lastSent > 5000) this._send(this.last); }, 1000);
    if (this.keepalive.unref) this.keepalive.unref();
  }

  _cmd(cmd, data = [], wantReply = false) {
    const b = new Array(this.packet).fill(0);
    b[0] = 0x00; b[1] = 0x08; b[2] = cmd[0]; b[3] = cmd[1];
    data.forEach((x, i) => { if (4 + i < b.length) b[4 + i] = x; });
    while (this.dev.readTimeout(0).length) { /* drop stale replies */ }
    this.dev.write(b);
    const end = Date.now() + 500;
    while (Date.now() < end) {
      const r = this.dev.readTimeout(Math.max(1, end - Date.now()));
      if (!r || !r.length) break;
      if (r[0] === 0x00) return wantReply ? r.slice(3) : r;
    }
    return null;
  }

  _write(ep, type, data) {
    this._cmd([0x0D, 0x00], ep);
    const first = Math.min(data.length, this.packet - 10);
    const len = data.length + 2;
    this._cmd([0x06, 0x00], [len & 0xFF, (len >> 8) & 0xFF, 0, 0, type[0], type[1], ...data.slice(0, first)]);
    for (let o = first; o < data.length; o += this.packet - 4) this._cmd([0x07, 0x00], data.slice(o, o + this.packet - 4));
    this._cmd([0x05, 0x01]);
  }

  _ledCounts() {
    this._cmd([0x0D, 0x00], [0x20, 0x00]);
    const r = this._cmd([0x08, 0x00], [], true);
    this._cmd([0x05, 0x01]);
    if (!r) return [];
    const out = [];
    for (let i = 0; i < Math.min(r[2], 8); i++) out.push((r[i * 4 + 6] << 8) | r[i * 4 + 5]);
    return out;
  }

  // Port setup: puts every fan port in "QL fan" mode (34 LEDs, the most a port takes) and,
  // on the XT, enables the extra RGB header when it has LEDs. Then switches to software control.
  _setPorts() {
    const b = new Array(15).fill(0);
    b[0] = 0x07;
    let start = 3, stop = 15;
    if (this.xt) {
      if (this.externalLeds > 0) { b[1] = 1; b[2] = 1; } else { start = 2; stop = 14; }
    } else { b[1] = 0x01; b[2] = 0x08; }
    for (let i = start; i < stop; i += 2) { b[i] = 0x01; b[i + 1] = 0x06; }
    this._write([0x1E, 0x00], [0x0D, 0x00], b);
    if (this.xt && this.externalLeds > 0) {
      const a = new Array(15).fill(0); a[0] = 0x07; a[1] = this.externalLeds;
      this._write([0x1D, 0x00], [0x0C, 0x00], a);
    }
    this._cmd([0x01, 0x03], [0x00, 0x02]);
  }

  _send(colors) {
    const data = [];
    let k = 0;
    this.zones.forEach((z, zi) => {
      for (let i = 0; i < z.ledsCount; i++) { const c = colors[k++] || [0, 0, 0]; data.push(c[0], c[1], c[2]); }
      if (zi > 0) for (let i = z.ledsCount; i < FAN_MAX; i++) data.push(0, 0, 0);
    });
    this._write([0x22, 0x00], [0x12, 0x00], data);
    this.lastSent = Date.now();
  }

  setDirect() { this.last = null; }
  setColors(colors) {
    const key = JSON.stringify(colors);
    if (key === this.lastKey && Date.now() - this.lastSent < 5000) return;
    this.lastKey = key; this.last = colors.map(c => c.slice());
    this._send(this.last);
  }
  resizeZone(zi, n) {
    const z = this.zones[zi];
    if (!z || z.ledsMin === z.ledsMax) return false;
    z.ledsCount = Math.max(z.ledsMin, Math.min(z.ledsMax, n));
    if (this.xt && zi === 0) { this.externalLeds = z.ledsCount; this._setPorts(); }
    this.lastKey = null;
    return true;
  }
  close() {
    clearInterval(this.keepalive);
    try { this._cmd([0x01, 0x03], [0x00, 0x01]); } catch { /* ignore */ } // back to the controller's own lighting
    try { this.dev.close(); } catch { /* ignore */ }
  }
}

function detect() {
  const out = [];
  for (const d of HID.devices()) {
    if (d.vendorId !== VID || !MODELS[d.productId] || d.usagePage !== 0xFF42) continue;
    try { out.push(new CommanderCore(d)); } catch (e) { out.push({ error: `${MODELS[d.productId]}: ${e.message}` }); }
  }
  return out;
}

module.exports = { detect, name: 'Corsair Commander Core' };
