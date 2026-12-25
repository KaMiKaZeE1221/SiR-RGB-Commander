// Logitech G devices that speak HID++ 2.0, wired or through a LIGHTSPEED receiver.
// Two lighting features are supported:
//   0x8070 "Color LED Effects" (G502 HERO, G403, G703, G903, G Pro ...)
//   0x8071 "RGB Effects"       (G502 X Plus, G502 X Lightspeed, G Pro X Superlight-era devices ...)
// Any Logitech device is probed (as OpenRGB does), so unknown models with these features work too.
'use strict';
const HID = require('node-hid');
const { RGBDevice, mode, MODE_FLAG, COLOR_MODE } = require('./base');
const { sleepSync } = require('./base');

const VID = 0x046D;
// Friendly names for models we know; other devices use the name they report themselves.
const NAMES = {
  0xC08B: 'G502 HERO Gaming Mouse', 0xC08D: 'G502 LIGHTSPEED (wired)', 0xC332: 'G502 Proteus Spectrum', 0xC08F: 'G403 HERO',
  0xC082: 'G403 Wireless (wired)', 0xC083: 'G403 Prodigy', 0xC087: 'G703 (wired)', 0xC090: 'G703 HERO (wired)',
  0xC086: 'G903 (wired)', 0xC091: 'G903 HERO (wired)', 0xC084: 'G203 Prodigy', 0xC092: 'G203 LIGHTSYNC', 0xC085: 'G Pro Gaming Mouse', 0xC088: 'G Pro Wireless (wired)',
  0xC095: 'G502 X PLUS (wired)', 0xC098: 'G502 X LIGHTSPEED (wired)', 0xC099: 'G502 X (wired)',
};
// LIGHTSPEED / Unifying receivers: the devices behind them answer on indexes 1-6.
const RECEIVERS = new Set([0xC539, 0xC53A, 0xC53F, 0xC541, 0xC545, 0xC547, 0xC54D, 0xC52B, 0xC532, 0xC548]);

const FX = { OFF: 0x0000, ON: 0x0001, SPECTRUM: 0x0003, WAVE: 0x0004, BREATHING: 0x000A };
const LOCATION_NAMES = { 1: 'Primary', 2: 'Logo' };

class LogitechHIDPP extends RGBDevice {
  constructor(dev, info, devIndex) {
    super();
    this.dev = dev;
    this.devIndex = devIndex;
    this.vendor = 'Logitech'; this.type = 'Mouse';
    this.location = `HID: ${info.path}${devIndex !== 0xFF ? ` #${devIndex}` : ''}`;
    this.serial = info.serialNumber || '';
    this._init(info);
  }

  _req(feature, cmd, data = [], timeout = 300) {
    const b = new Array(20).fill(0);
    b[0] = 0x11; b[1] = this.devIndex; b[2] = feature; b[3] = cmd;
    data.forEach((v, i) => { b[4 + i] = v; });
    for (let i = 0; i < 8; i++) { const r = this.dev.readTimeout(0); if (!r || !r.length) break; }
    this.dev.write(b);
    if (timeout === 0) return null; // fire-and-forget (per-frame color updates)
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      const r = this.dev.readTimeout(Math.max(1, end - Date.now()));
      if (!r || !r.length) return null;
      if (r[1] !== this.devIndex) continue; // another device on the same receiver
      if (r[0] === 0x11 && r[2] === feature && (r[3] & 0xF0) === (cmd & 0xF0)) return r.slice(4);
      if ((r[0] === 0x10 || r[0] === 0x11) && (r[2] === 0xFF || r[2] === 0x8F) && r[3] === feature) return null; // HID++ 2.0 / 1.0 error
    }
    return null;
  }

  _feature(id) { const r = this._req(0x00, 0x01, [id >> 8, id & 0xFF]); return r && r[0] ? r[0] : 0; }

  _readName() {
    const idx = this._feature(0x0005); // DeviceNameType
    if (!idx) return '';
    const len = (this._req(idx, 0x00) || [0])[0];
    let s = '';
    while (s.length < len) {
      const r = this._req(idx, 0x10, [s.length]);
      if (!r) break;
      const part = Buffer.from(r).toString('latin1').replace(/\0.*$/s, '');
      if (!part) break;
      s += part;
    }
    return s.slice(0, len).trim();
  }

  _init(info) {
    let fx8070 = this._feature(0x8070);
    let fx8071 = fx8070 ? 0 : this._feature(0x8071);
    if (!fx8070 && !fx8071) throw new Error('no RGB lighting feature');
    this.rgb = fx8070 || fx8071;
    this.v2 = !!fx8071;
    this.name = NAMES[info.productId] && this.devIndex === 0xFF ? NAMES[info.productId] : (this._readName() || info.product || 'Logitech device');
    if (!/^(Logitech|G\d|PRO)/i.test(this.name)) this.name = 'Logitech ' + this.name;
    if (/keyboard|\bG(213|413|512|513|613|713|715|813|815|910|915)\b/i.test(this.name)) this.type = 'Keyboard';
    else if (/headset|\bG(433|633|635|733|933|935)\b|PRO X Wireless Gaming Headset/i.test(this.name)) this.type = 'Headset';
    else if (/powerplay/i.test(this.name)) this.type = 'Mousemat';
    this.description = `Logitech HID++ 2.0 (feature ${this.v2 ? '0x8071' : '0x8070'})`;

    this.lz = this.v2 ? this._clusters8071() : this._zones8070();
    if (!this.lz.length) throw new Error('No lighting zones reported');

    if (this.lz.length > 2) {
      // Many separately lit LEDs (e.g. the G502 X PLUS light strip): one zone so effects flow along it.
      this.zones = [{ name: 'Lighting', type: 1, ledsCount: this.lz.length, ledsMin: this.lz.length, ledsMax: this.lz.length }];
    } else {
      this.zones = this.lz.map((z, i) => ({ name: LOCATION_NAMES[z.loc] ? `${LOCATION_NAMES[z.loc]} Zone` : `Zone ${i + 1}`, type: 0, ledsCount: 1, ledsMin: 1, ledsMax: 1 }));
    }
    this.modes = [
      mode('Direct', -1, { flags: MODE_FLAG.PER_LED, colorMode: COLOR_MODE.PER_LED }),
      mode('Off', FX.OFF),
      mode('Static', FX.ON, { flags: MODE_FLAG.SPECIFIC, colorsMin: 1, colorsMax: 1, colorMode: COLOR_MODE.SPECIFIC, colors: [[0, 160, 255]] }),
      mode('Breathing', FX.BREATHING, { flags: MODE_FLAG.SPECIFIC | MODE_FLAG.SPEED | MODE_FLAG.BRIGHTNESS, colorsMin: 1, colorsMax: 1, colorMode: COLOR_MODE.SPECIFIC, colors: [[0, 160, 255]], speedMin: 20, speedMax: 1, speed: 10, brightnessMin: 1, brightnessMax: 100, brightness: 100 }),
      mode('Spectrum Cycle', FX.SPECTRUM, { flags: MODE_FLAG.SPEED | MODE_FLAG.BRIGHTNESS, speedMin: 20, speedMax: 1, speed: 10, brightnessMin: 1, brightnessMax: 100, brightness: 100 }),
    ].filter(m => m.value < 0 || this.lz.every(z => z.fx.some(f => f.id === m.value)));
    this.direct = false;
    this.last = [];
  }

  _zones8070() {
    const info = this._req(this.rgb, 0x00);
    const nz = info ? info[0] : 0;
    const out = [];
    for (let z = 0; z < nz; z++) {
      const zi = this._req(this.rgb, 0x10, [z]);
      if (!zi) continue;
      const fx = [];
      for (let i = 0; i < zi[3]; i++) {
        const e = this._req(this.rgb, 0x20, [z, i]);
        if (e) fx.push({ index: i, id: (e[2] << 8) | e[3] });
      }
      out.push({ zone: zi[0], loc: (zi[1] << 8) | zi[2], fx });
    }
    return out;
  }

  // 0x8071: GetInfo(0xFF,0xFF) gives the cluster (LED group) count, GetInfo(i,0xFF) a cluster, GetInfo(i,n) its effect n.
  _clusters8071() {
    const info = this._req(this.rgb, 0x00, [0xFF, 0xFF, 0, 0, 0]);
    const n = info ? ((info[1] << 8) | info[2]) : 0;
    const out = [];
    for (let i = 0; i < Math.min(n, 64); i++) {
      const c = this._req(this.rgb, 0x00, [i, 0xFF, 0]);
      if (!c) continue;
      const fx = [];
      for (let f = 0; f < c[4]; f++) {
        const e = this._req(this.rgb, 0x00, [i, f, 0]);
        if (e) fx.push({ index: f, id: (e[2] << 8) | e[3] });
      }
      out.push({ zone: i, loc: (c[2] << 8) | c[3], fx });
    }
    // take the lighting over from the onboard firmware (RGB and its power handling), as G HUB does
    this._req(this.rgb, 0x50, [1, 3, 5]);
    return out;
  }

  _setEffect(z, fxId, color, speed = 10, brightness = 100, wait = 100) {
    const f = z.fx.find(x => x.id === fxId);
    if (!f) return;
    const d = new Array(16).fill(0);
    d[0] = z.zone; d[1] = f.index; d[2] = color[0]; d[3] = color[1]; d[4] = color[2];
    const s = speed * 100;
    if (fxId === FX.SPECTRUM) { d[7] = s >> 8; d[8] = s & 0xFF; d[9] = brightness; }
    if (fxId === FX.BREATHING) { d[5] = s >> 8; d[6] = s & 0xFF; d[8] = brightness; }
    d[12] = this.v2 ? 0x01 : 0x00; // volatile: don't write to onboard memory
    this._req(this.rgb, this.v2 ? 0x10 : 0x30, d, wait);
  }

  setDirect() {
    if (this.v2) this._req(this.rgb, 0x50, [1, 3, 5]);
    else this._req(this.rgb, 0x80, [1, 1]); // take software control
    this.direct = true; this.last = [];
  }

  setColors(colors) {
    if (!this.direct) this.setDirect();
    this.lz.forEach((z, i) => {
      const c = colors[i] || [0, 0, 0];
      const p = this.last[i];
      if (p && p[0] === c[0] && p[1] === c[1] && p[2] === c[2]) return;
      this._setEffect(z, FX.ON, c, 10, 100, 0);
      this.last[i] = c.slice();
    });
  }

  setHardwareMode(m, opts = {}) {
    if (!this.v2) this._req(this.rgb, 0x80, [0, 0]); // hand control back to the onboard profile engine
    this.direct = false;
    const color = (opts.colors && opts.colors[0]) || m.colors[0] || [0, 0, 0];
    for (const z of this.lz) this._setEffect(z, m.value, color, opts.speed ?? m.speed, opts.brightness ?? m.brightness);
  }

  close() { if (this.ownsHandle) { try { this.dev.close(); } catch { /* ignore */ } } }
}

function detect() {
  const out = [];
  const seen = new Set();
  for (const d of HID.devices()) {
    if (d.vendorId !== VID || d.usagePage !== 0xFF00 || d.usage !== 2 || seen.has(d.path)) continue;
    seen.add(d.path);
    let handle;
    try { handle = new HID.HID(d.path); } catch (e) { if (NAMES[d.productId]) out.push({ error: `${NAMES[d.productId]}: ${e.message}` }); continue; }
    const indexes = RECEIVERS.has(d.productId) ? [1, 2, 3, 4, 5, 6] : [0xFF];
    const found = [];
    let err = null;
    for (const idx of indexes) {
      // the device sometimes misses the first request right after other HID traffic, so retry a few times
      const tries = RECEIVERS.has(d.productId) ? 1 : 3;
      for (let t = 0; t < tries; t++) {
        try { found.push(new LogitechHIDPP(handle, d, idx)); break; } catch (e) { err = e; if (/no RGB/.test(e.message)) break; sleepSync(250); }
      }
    }
    if (found.length) { found[0].ownsHandle = true; found.forEach(f => out.push(f)); }
    else {
      try { handle.close(); } catch { /* ignore */ }
      // only report failures for models we expected to light up
      if (NAMES[d.productId] && err && !/no RGB/.test(err.message)) out.push({ error: `${NAMES[d.productId]}: ${err.message}` });
    }
  }
  return out;
}

module.exports = { detect, name: 'Logitech HID++' };
