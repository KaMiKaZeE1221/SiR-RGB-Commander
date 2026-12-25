// ASUS Aura USB motherboard controller (e.g. 0B05:1939 on ROG STRIX B550-A).
// Protocol: 65-byte HID output reports starting with report id 0xEC.
'use strict';
const HID = require('node-hid');
const { RGBDevice, mode, MODE_FLAG, COLOR_MODE, sleepSync } = require('./base');

const VID = 0x0B05;
const PIDS = [0x1867, 0x1872, 0x18A3, 0x18A5, 0x18F3, 0x1939, 0x19AF, 0x1AA6, 0x1BED]; // addressable controllers + motherboards (B550, X570, Z690, Z790, X670 ...)
const LEDS_PER_PACKET = 20;

const MODES = [
  ['Off', 0, false], ['Static', 1, true], ['Breathing', 2, true], ['Flashing', 3, true], ['Spectrum Cycle', 4, false],
  ['Rainbow', 5, false], ['Spectrum Cycle Breathing', 6, false], ['Chase Fade', 7, true], ['Spectrum Cycle Chase Fade', 8, false],
  ['Chase', 9, true], ['Spectrum Cycle Chase', 10, false], ['Spectrum Cycle Wave', 11, false], ['Chase Rainbow Pulse', 12, false],
  ['Random Flicker', 13, false], ['Gentle Transition', 16, false], ['Wave Propagation', 17, false], ['Wave Propagation Pause', 18, false], ['Red Pulse', 19, false],
];

class AsusAuraUSB extends RGBDevice {
  constructor(info, settings) {
    super();
    this.dev = new HID.HID(info.path);
    this.vendor = 'ASUS'; this.type = 'Motherboard';
    this.description = 'ASUS Aura USB controller';
    this.location = `HID: ${info.path}`;
    this.serial = info.serialNumber || '';
    this.boardName = settings.boardName || 'ASUS Aura Motherboard';
    this.argbDefault = settings.argbDefault || 30;
    this._init(settings.zoneSizes || {});
  }

  _write(bytes) {
    const b = new Array(65).fill(0);
    b[0] = 0xEC;
    bytes.forEach((v, i) => { b[i + 1] = v; });
    this.dev.write(b);
  }
  _drain() { for (let i = 0; i < 64; i++) { const r = this.dev.readTimeout(10); if (!r || !r.length) break; } }
  _request(bytes, expect, timeout = 500) {
    this._drain();
    this._write(bytes);
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      const r = this.dev.readTimeout(Math.max(1, end - Date.now()));
      if (!r || !r.length) break;
      if (r[1] === expect) return r;
    }
    return null;
  }

  _init(sizes) {
    const fw = this._request([0x82], 0x02);
    if (fw) this.version = Buffer.from(fw.slice(2, 18)).toString('latin1').replace(/\0.*$/, '');
    const cfg = this._request([0xB0], 0x30);
    if (!cfg) throw new Error('Aura controller did not return its config table');
    const t = cfg.slice(4, 64);
    const totalMb = t[0x1B];
    let rgbHeaders = t[0x1D];
    const argbHeaders = t[0x02];
    if (totalMb < rgbHeaders) rgbHeaders = 0;

    // Ask which effect channel drives what (newer firmware); fall back to the classic layout.
    const chans = [];
    for (let ch = 0; ch < 16; ch++) {
      this._drain();
      this._write([0x31, ch]);
      const r = this._request([0xB1], 0x31, 300);
      if (!r || r[2] !== ch || r[3] === 0) break;
      chans.push({ ch, type: r[3] });
    }
    const fixed = chans.filter(c => (c.type & 0xF0) === 0x10).map(c => c.ch);
    const argbMap = new Array(argbHeaders).fill(-1);
    chans.filter(c => (c.type & 0xF0) === 0x20).forEach(c => { const i = c.type & 0x0F; if (i < argbHeaders) argbMap[i] = c.ch; });
    const useInfo = chans.length && (totalMb === 0 || fixed.length) && argbMap.every(x => x >= 0);
    const fromZero = this.version.startsWith('AULA3-AR32');

    this.channels = []; // { effect, direct, leds, kind }
    let effectCh = 0;
    if (totalMb > 0) {
      const eff = useInfo ? fixed[0] : (fromZero ? argbHeaders : effectCh++);
      this.channels.push({ effect: eff, direct: 0x04, leds: totalMb, headers: rgbHeaders, kind: 'fixed' });
    }
    for (let i = 0; i < argbHeaders; i++) {
      const eff = useInfo ? argbMap[i] : effectCh;
      effectCh++;
      this.channels.push({ effect: eff, direct: i, leds: 1, kind: 'argb', header: i });
    }
    this.effectChannels = useInfo ? chans.map(c => c.ch) : this.channels.map(c => c.effect);

    // Zones
    this.zones = [];
    for (const c of this.channels) {
      if (c.kind === 'fixed') {
        const onboard = c.leds - (c.headers || 0);
        if (onboard > 0) this.zones.push({ name: 'Aura Mainboard', type: 1, ledsCount: onboard, ledsMin: onboard, ledsMax: onboard, channel: c, offset: 0 });
        for (let h = 0; h < (c.headers || 0); h++) this.zones.push({ name: `RGB Header ${h + 1} (12V)`, type: 0, ledsCount: 1, ledsMin: 1, ledsMax: 1, channel: c, offset: onboard + h });
      } else {
        const key = `Addressable RGB Header ${c.header + 1}`;
        const n = sizes[key] !== undefined ? sizes[key] : this.argbDefault;
        this.zones.push({ name: key, type: 1, ledsCount: n, ledsMin: 0, ledsMax: 240, channel: c });
      }
    }
    this.name = this.boardName;

    this.modes = [mode('Direct', 0xFF, { flags: MODE_FLAG.PER_LED, colorMode: COLOR_MODE.PER_LED })]
      .concat(MODES.map(([n, v, col]) => mode(n, v, col ? { flags: MODE_FLAG.SPECIFIC, colorsMin: 1, colorsMax: 1, colorMode: COLOR_MODE.SPECIFIC, colors: [[255, 0, 80]] } : {})));

    // Switch to the "gen1" protocol, then put every effect channel into direct mode.
    this._write([0x52, 0x53, 0x00, 0x01]);
    this.dev.readTimeout(100);
    sleepSync(50);
    this.direct = false;
  }

  _sendEffect(ch, m) { this._write([0x35, ch, 0x00, 0x00, m]); }

  setDirect() {
    for (const ch of this.effectChannels) this._sendEffect(ch, 0xFF);
    this.direct = true;
  }

  _sendDirect(device, colors) {
    const n = colors.length;
    let done = 0, offset = 0, cmd = device;
    while (done < n) {
      let inPkt = LEDS_PER_PACKET;
      if (done + inPkt >= n) { inPkt = n - done; cmd |= 0x80; }
      const bytes = [0x40, cmd, offset & 0xFF, inPkt];
      for (let i = 0; i < inPkt; i++) { const c = colors[done + i]; bytes.push(c[0], c[1], c[2]); }
      this._write(bytes);
      done += inPkt; offset += inPkt;
      if (done > 255) { cmd |= 0x10; offset = done - 256; }
    }
  }

  setColors(colors) {
    if (!this.direct) this.setDirect();
    // Zones that share a channel (onboard LEDs + 12V headers) go out as one packet set.
    const per = new Map();
    let o = 0;
    for (const z of this.zones) {
      if (!per.has(z.channel)) per.set(z.channel, []);
      const arr = per.get(z.channel);
      for (let i = 0; i < z.ledsCount; i++) arr[(z.offset || 0) + i] = colors[o + i] || [0, 0, 0];
      o += z.ledsCount;
    }
    for (const [ch, arr] of per) if (arr.length) this._sendDirect(ch.direct, Array.from(arr, c => c || [0, 0, 0]));
  }

  setHardwareMode(m, opts = {}) {
    this.direct = false;
    const color = (opts.colors && opts.colors[0]) || m.colors[0] || [255, 0, 80];
    let start = 0;
    for (const c of this.channels) {
      this._sendEffect(c.effect, m.value);
      if (m.colorMode === COLOR_MODE.SPECIFIC) {
        const mask = ((1 << c.leds) - 1) << start;
        const bytes = [0x36, (mask >> 8) & 0xFF, mask & 0xFF, 0x00];
        while (bytes.length < 4 + 3 * start) bytes.push(0);
        for (let i = 0; i < c.leds; i++) bytes.push(color[0], color[1], color[2]);
        this._write(bytes);
      }
      start += c.leds;
    }
  }

  resizeZone(zi, n) { const z = this.zones[zi]; if (!z || z.ledsMin === z.ledsMax) return false; z.ledsCount = Math.max(z.ledsMin, Math.min(z.ledsMax, n)); return true; }

  close() { try { this.dev.close(); } catch { /* ignore */ } }
}

function detect(settings) {
  const out = [];
  const seen = new Set();
  for (const d of HID.devices()) {
    if (d.vendorId !== VID || !PIDS.includes(d.productId) || d.usagePage !== 0xFF72 || seen.has(d.path)) continue;
    seen.add(d.path);
    try { out.push(new AsusAuraUSB(d, settings)); } catch (e) { out.push({ error: `ASUS Aura USB: ${e.message}` }); }
  }
  return out;
}

module.exports = { detect, name: 'ASUS Aura USB' };
