// Lighting engine: owns the built-in hardware layer, renders effects every frame
// and streams the LED colors to every device that is under software control.
'use strict';
const os = require('os');
const { EventEmitter } = require('events');
const { NativeBackend } = require('./native-backend');
const FX = require('./effects');

const zoneKeyOf = (dev, zone) => `${dev.key}::${zone.name}`;

class Engine extends EventEmitter {
  constructor(store) {
    super();
    this.store = store;
    this.client = null;
    this.devices = [];
    this.status = { connected: false, connecting: false, error: '', drivers: [], errors: [], fps: 0 };
    this.plan = null;
    this.instances = new Map();
    this.audio = { ...FX.SILENT_AUDIO, bands: new Float32Array(16) };
    this.screen = FX.BLACK_SCREEN;
    this.screenSampler = null;
    this.cpu = 0;
    this._cpuPrev = null;
    this.t0 = Date.now();
    this.last = Date.now();
    this.frames = 0; this._fpsT = Date.now();
    this.previewEnabled = true;
    this._needs = { audio: false, screen: false };
    this.flash = null; // { key, until }  identify-device blink
  }

  // ---------- lifecycle ----------
  start() {
    this._loopTimer = null;
    this._restartLoop();
    this._cpuTimer = setInterval(() => this._sampleCpu(), 500);
    this.connect();
  }

  _restartLoop() {
    clearInterval(this._loopTimer);
    const fps = Math.max(5, Math.min(60, this.store.settings.fps || 30));
    this._loopTimer = setInterval(() => this._tick(), 1000 / fps);
  }

  async stop(exitMode) {
    clearInterval(this._loopTimer); clearInterval(this._cpuTimer); clearTimeout(this._reconnect); clearTimeout(this._screenTimer);
    if (this.client && this.client.connected) {
      try {
        if (exitMode === 'off') {
          for (const d of this.devices) { await this.client.setCustomMode(d.index); await this.client.updateLeds(d.index, d.leds.map(() => [0, 0, 0])); }
        } else if (exitMode === 'hardware') {
          for (const d of this.devices) {
            const m = d.modes.find(x => /rainbow|spectrum/i.test(x.name)) || d.modes.find(x => !/direct|off/i.test(x.name));
            if (m) await this.client.updateMode(d.index, m);
          }
        }
        await new Promise(r => setTimeout(r, 150));
      } catch { /* ignore */ }
      await this.client.disconnect();
    }
  }

  async connect() {
    clearTimeout(this._reconnect);
    if (this.status.connecting) return;
    this._setStatus({ connecting: true, error: '' });
    if (!this.client) {
      this.client = new NativeBackend();
      this.client.on('close', () => { this._setStatus({ connected: false, error: 'Hardware layer stopped; restarting…' }); this.devices = []; this.emit('devices', []); this._scheduleReconnect(); });
      this.client.on('error', e => console.error('device host', e));
    }
    const c = this.client;
    try {
      this.devices = [];
      await c.connect();
      this._setStatus({ connected: true, connecting: false, drivers: c.drivers, errors: c.errors });
      await this.refreshDevices();
    } catch (e) {
      this._setStatus({ connected: false, connecting: false, error: e.message });
      this._scheduleReconnect();
    }
  }

  _scheduleReconnect() { clearTimeout(this._reconnect); this._reconnect = setTimeout(() => this.connect(), 4000); }

  _setStatus(p) { Object.assign(this.status, p); if (p.connected === false || p.connected === true) this.status.connecting = false; this.emit('status', this.status); }

  async refreshDevices() {
    if (!this.client || !this.client.connected) return;
    try {
      let list = await this.client.getAllControllers();
      // Apply saved LED counts for resizable (addressable header) zones.
      let resized = false;
      for (const d of list) {
        d.key = this._key(d, list);
        for (const z of d.zones) {
          const want = this.store.settings.zoneSizes[`${d.key}::${z.name}`];
          if (want !== undefined && z.ledsMin !== z.ledsMax && want !== z.ledsCount) {
            await this.client.resizeZone(d.index, z.index, Math.max(z.ledsMin, Math.min(z.ledsMax, want)));
            resized = true;
          }
        }
      }
      if (resized) { list = await this.client.getAllControllers(); list.forEach(d => { d.key = this._key(d, list); }); }
      // Custom LED counts on fixed zones: effects render that many "virtual" LEDs and the result is
      // resampled to what the hardware really has (e.g. a GPU whose controller takes a single colour).
      for (const d of list) {
        let start = 0, pstart = 0; const leds = []; d.remap = false;
        for (const z of d.zones) {
          z.physCount = z.ledsCount; z.physStart = pstart; z.fixed = z.ledsMin === z.ledsMax; z.virtual = false;
          const want = this.store.settings.zoneSizes[`${d.key}::${z.name}`];
          if (z.fixed && want > 0 && want !== z.ledsCount) { z.ledsCount = Math.min(300, Math.round(want)); z.virtual = true; d.remap = true; }
          z.start = start;
          for (let i = 0; i < z.ledsCount; i++) leds.push({ name: z.ledsCount > 1 ? `${z.name} ${i + 1}` : z.name });
          start += z.ledsCount; pstart += z.physCount;
        }
        if (d.remap) d.leds = leds;
        d.physLeds = pstart;
      }
      list.forEach(d => { d.buf = d.leds.map(() => [0, 0, 0]); d.sent = null; d._applied = null; });
      this.devices = list;
      this.emit('devices', this.summary());
      this.applyModes(true);
    } catch (e) {
      this._setStatus({ error: 'Failed to read devices: ' + e.message });
    }
  }

  _key(d, list) {
    const same = list.filter(x => x.name === d.name);
    return same.length > 1 ? `${d.name} #${same.indexOf(d) + 1}` : d.name;
  }

  summary() {
    return this.devices.map(d => ({
      index: d.index, key: d.key, name: d.name, vendor: d.vendor, type: d.typeName, description: d.description,
      location: d.location, serial: d.serial, version: d.version, perLed: d.perLed, ledCount: d.leds.length,
      modes: d.modes.map(m => ({
        name: m.name, flags: m.flags, speedMin: m.speedMin, speedMax: m.speedMax, speed: m.speed,
        brightnessMin: m.brightnessMin, brightnessMax: m.brightnessMax, brightness: m.brightness,
        colorsMin: m.colorsMin, colorsMax: m.colorsMax, colorMode: m.colorMode, direction: m.direction,
        colors: m.colors.map(FX.rgbToHex),
      })),
      activeMode: d.activeMode,
      zones: d.zones.map(z => ({ name: z.name, type: z.type, count: z.ledsCount, min: z.ledsMin, max: z.ledsMax, fixed: !!z.fixed, physical: z.physCount ?? z.ledsCount, virtual: !!z.virtual, start: z.start, matrix: z.matrix ? { w: z.matrix.width, h: z.matrix.height, map: z.matrix.map } : null })),
    }));
  }

  // ---------- configuration ----------
  devCfg(d) {
    const p = this.store.profile;
    return Object.assign({ mode: d.perLed ? 'software' : 'hardware', brightness: 100, balance: [100, 100, 100], reverse: false, hw: null }, p.devices[d.key]);
  }
  zoneCfg(d, z) { return Object.assign({ source: 'sync' }, this.store.profile.zones[zoneKeyOf(d, z)]); }

  // Called whenever the profile / power state changes.
  applyModes(force = false) {
    this.plan = null;
    if (!this.client || !this.client.connected) return;
    const power = this.store.settings.power;
    for (const d of this.devices) {
      const cfg = this.devCfg(d);
      const mode = power ? cfg.mode : (cfg.mode === 'untouched' ? 'untouched' : 'off');
      const sig = JSON.stringify([mode, mode === 'hardware' ? cfg.hw : null]);
      if (!force && d._applied === sig) continue;
      d._applied = sig; d.sent = null; d._assist = null; d._slowSig = null;
      try {
        if (mode === 'software') this.client.setCustomMode(d.index);
        else if (mode === 'off') {
          const off = d.modes.find(m => /^off$/i.test(m.name));
          if (off && !d.perLed) this.client.updateMode(d.index, off);
          else { this.client.setCustomMode(d.index); this.client.updateLeds(d.index, d.leds.map(() => [0, 0, 0])); }
        } else if (mode === 'hardware') {
          const hw = cfg.hw || {};
          const m = d.modes.find(x => x.name === hw.mode) || d.modes.find(x => !/direct/i.test(x.name)) || d.modes[0];
          if (m) {
            const colors = (hw.colors && hw.colors.length ? hw.colors : m.colors.map(FX.rgbToHex)).slice(0, Math.max(m.colorsMax, 0)).map(FX.hexToRgb);
            while (colors.length < m.colorsMin) colors.push([255, 0, 80]);
            const clampR = (v, a, b) => Math.max(Math.min(a, b), Math.min(Math.max(a, b), v));
            this.client.updateMode(d.index, m, {
              colors: m.colorMode === 2 || m.colorMode === 1 ? colors : m.colors,
              speed: hw.speed !== undefined ? clampR(hw.speed, m.speedMin, m.speedMax) : m.speed,
              brightness: hw.brightness !== undefined ? clampR(hw.brightness, m.brightnessMin, m.brightnessMax) : m.brightness,
              direction: hw.direction !== undefined ? hw.direction : m.direction,
            });
          }
        }
      } catch (e) { /* device busy; will retry on next apply */ }
    }
  }

  setFps() { this._restartLoop(); }

  identify(key) { this.flash = { key, until: Date.now() + 2500 }; }

  // ---------- inputs ----------
  setAudio(a) {
    if (!a) return;
    this.audio = { bands: Float32Array.from(a.bands || []), level: a.level || 0, bass: a.bass || 0, mid: a.mid || 0, treble: a.treble || 0, beatId: a.beatId || 0 };
  }

  _sampleCpu() {
    const cpus = os.cpus();
    let idle = 0, total = 0;
    cpus.forEach(c => { for (const k in c.times) total += c.times[k]; idle += c.times.idle; });
    if (this._cpuPrev) {
      const di = idle - this._cpuPrev.idle, dt = total - this._cpuPrev.total;
      const load = dt > 0 ? 1 - di / dt : 0;
      this.cpu = this.cpu * 0.5 + load * 0.5;
    }
    this._cpuPrev = { idle, total };
  }

  _pollScreen() {
    clearTimeout(this._screenTimer);
    if (!this._needs.screen || !this.screenSampler) return;
    this.screenSampler().then(s => { if (s) this.screen = s; }).catch(() => {}).finally(() => {
      this._screenTimer = setTimeout(() => this._pollScreen(), 66);
    });
  }

  _setNeeds(n) {
    if (n.audio !== this._needs.audio) this.emit('needAudio', n.audio);
    const startScreen = n.screen && !this._needs.screen;
    this._needs = n;
    if (startScreen) this._pollScreen();
  }

  // ---------- rendering ----------
  _buildPlan() {
    const prof = this.store.profile;
    const groups = [];
    const syncTargets = [];
    const offTargets = [];
    for (const d of this.devices) {
      const cfg = this.devCfg(d);
      if (cfg.mode !== 'software') continue;
      for (const z of d.zones) {
        if (!z.ledsCount) continue;
        const zc = this.zoneCfg(d, z);
        const tgt = { d, z, reverse: !!cfg.reverse };
        if (zc.source === 'off') offTargets.push(tgt);
        else if (zc.source === 'custom' && zc.effect) groups.push({ key: 'z:' + zoneKeyOf(d, z), effect: zc.effect, params: zc.params, targets: [tgt] });
        else syncTargets.push(tgt);
      }
    }
    const g = prof.global || { effect: 'rainbowWave', params: {} };
    if (prof.span) { if (syncTargets.length) groups.push({ key: 'sync', effect: g.effect, params: g.params, targets: syncTargets }); }
    else syncTargets.forEach(t => groups.push({ key: 'sync:' + zoneKeyOf(t.d, t.z), effect: g.effect, params: g.params, targets: [t] }));

    const used = new Set();
    let audio = false, screen = false;
    this.planId = (this.planId || 0) + 1; this.planAt = Date.now();
    for (const gr of groups) {
      gr.n = gr.targets.reduce((a, t) => a + t.z.ledsCount, 0);
      const ik = `${gr.key}|${gr.effect}|${gr.n}`;
      used.add(ik);
      if (!this.instances.has(ik)) this.instances.set(ik, FX.instance(gr.effect, gr.n));
      gr.inst = this.instances.get(ik);
      gr.p = FX.resolve(gr.effect, gr.params);
      const def = FX.byId[gr.effect];
      if (def && def.needs === 'audio') audio = true;
      if (def && def.needs === 'screen') screen = true;
    }
    for (const k of [...this.instances.keys()]) if (!used.has(k)) this.instances.delete(k);
    this._setNeeds({ audio, screen });
    const still = groups.every(gr => gr.effect === 'static' || (gr.effect === 'gradient' && !(gr.p.speed > 0)));
    return { groups, offTargets, still };
  }

  invalidate() { this.plan = null; }

  // Software effect -> the device's own animation, for hardware that can't show a live stream smoothly.
  _assistFor(d, k) {
    const g = this.plan && this.plan.groups.find(gr => gr.targets.some(t => t.d === d));
    if (!g) return null;
    const p = g.p || {}, id = g.effect;
    const pick = names => d.modes.find(m => names.includes(m.name));
    const first = (...v) => v.find(x => Array.isArray(x)) || [255, 255, 255];
    let m = null, colors = null;
    if (id === 'breathing') { m = pick(['Breathing']); colors = [first(p.colors && p.colors[0])]; }
    else if (id === 'spectrum' || id === 'rainbowWave' || id === 'plasma') m = pick(['Spectrum', 'Rainbow']);
    else if (id === 'colorWave' || (id === 'gradient' && p.speed > 0)) { m = pick(['Fade In']); colors = [first(p.colors && p.colors[0]), first(p.colors && p.colors[1], p.colors && p.colors[0])]; }
    else if (id === 'strobe') { m = pick(['Flashing']); colors = [first(p.colors && p.colors[0])]; }
    else if (id === 'heartbeat') { m = pick(['Double Flashing']); colors = [first(p.color)]; }
    else if (id === 'police') { m = pick(['Double Flashing']); colors = [first(p.a)]; }
    else {
      // No direct match: a smooth fade between the effect's two main colours.
      const FIRE = { classic: [[255, 32, 0], [255, 140, 0]], blue: [[0, 64, 255], [0, 192, 255]], green: [[32, 255, 0], [160, 255, 64]], purple: [[128, 0, 255], [255, 64, 255]] };
      const c = p.colors || [];
      const two = id === 'fire' ? FIRE[p.palette] || FIRE.classic
        : id === 'aurora' ? [c[0], c[2] || c[1]]
        : id === 'ocean' ? [c[1], c[2]]
        : id === 'comet' ? [p.color, p.background]
        : (id === 'twinkle' || id === 'ripple'|| id === 'marquee') ? [c[0], c[1] || p.background]
        : null;
      if (two) { m = pick(['Fade In']); colors = [first(two[0]), first(two[1], two[0])]; }
    }
    if (!m) return null;
    const opts = {};
    if (m.brightnessMax) opts.brightness = Math.max(m.brightnessMin || 0, Math.round(m.brightnessMax * Math.min(1, k)));
    if (m.speedMax > m.speedMin) opts.speed = m.speedMin + Math.round((m.speedMax - m.speedMin) * Math.max(0, Math.min(100, p.speed ?? 50)) / 100);
    if (colors) opts.colors = colors.map(c => m.brightnessMax ? c.slice() : c.map(v => Math.round(v * Math.min(1, k))));
    return { mode: m, opts };
  }

  _tick() {
    const now = Date.now();
    const dt = Math.min(0.1, (now - this.last) / 1000);
    this.last = now;
    const t = (now - this.t0) / 1000;
    // Nothing moves (static colours): refresh only twice a second instead of every frame.
    if (this.plan && this.plan.still && !(this.flash && this.flash.until > now) && now - (this._stillAt || 0) < 500) return;
    this._stillAt = now;
    if (!this.plan) this.plan = this._buildPlan();
    const prof = this.store.profile;
    const power = this.store.settings.power;
    const ctx = { t, dt, audio: this.audio, cpu: this.cpu, screen: this.screen };

    for (const g of this.plan.groups) {
      const out = g.inst.render(ctx, g.p);
      let o = 0;
      for (const tg of g.targets) {
        const { d, z } = tg;
        for (let i = 0; i < z.ledsCount; i++) {
          const src = out[o + (tg.reverse ? z.ledsCount - 1 - i : i)];
          d.buf[z.start + i] = src;
        }
        o += z.ledsCount;
      }
    }
    for (const { d, z } of this.plan.offTargets) for (let i = 0; i < z.ledsCount; i++) d.buf[z.start + i] = [0, 0, 0];

    const master = (prof.brightness ?? 100) / 100;
    const frame = {};
    const flashing = this.flash && this.flash.until > now ? this.flash.key : null;
    for (const d of this.devices) {
      const cfg = this.devCfg(d);
      const isFlash = flashing === d.key;
      if ((cfg.mode !== 'software' || !power) && !isFlash) continue;
      if (isFlash && !d._flashCustom) { this.client.setCustomMode(d.index); d._flashCustom = true; }
      const k = master * (cfg.brightness ?? 100) / 100;
      const bal = cfg.balance || [100, 100, 100];
      const n = d.leds.length;
      const bytes = new Uint8Array(n * 3);
      const on = Math.floor(now / 250) % 2 === 0;
      for (let i = 0; i < n; i++) {
        const c = isFlash ? (on ? [255, 255, 255] : [0, 0, 0]) : (d.buf[i] || [0, 0, 0]);
        const kk = isFlash ? 1 : k;
        bytes[i * 3] = Math.max(0, Math.min(255, c[0] * kk * bal[0] / 100));
        bytes[i * 3 + 1] = Math.max(0, Math.min(255, c[1] * kk * bal[1] / 100));
        bytes[i * 3 + 2] = Math.max(0, Math.min(255, c[2] * kk * bal[2] / 100));
      }
      frame[d.index] = bytes;
      // Devices that can't follow a live stream: run the matching built-in animation instead.
      if (!isFlash && d.hwAssist && this.client && this.client.connected) {
        const a = this._assistFor(d, k);
        if (a) {
          const sig = JSON.stringify(a);
          if (d._assist !== sig) { d._assist = sig; d.sent = null; this.client.updateMode(d.index, a.mode, a.opts); }
          continue;
        }
        if (d._assist) { d._assist = null; d.sent = null; d._slowSig = null; this.client.setCustomMode(d.index); }
      }
      // Slow devices (each update is a full stored transaction) only get a frame once the lighting settles.
      if (!isFlash && d.slowDirect) {
        const sig = [this.planId, k, bal.join()].join('|');
        if (d._slowSig === sig || now - this.planAt < 400) continue;
        d._slowSig = sig; d.sent = null;
      }
      if (this.client && this.client.connected) { // the device host keeps only the newest frame per device
        if (!d.sent || !buffersEqual(d.sent, bytes)) {
          let cols;
          if (d.remap) {
            // Resample each zone's virtual LEDs onto its physical LEDs (centre sample keeps colours vivid).
            cols = new Array(d.physLeds);
            for (const z of d.zones) for (let p = 0; p < z.physCount; p++) {
              const v = z.start + Math.min(z.ledsCount - 1, Math.floor((p + 0.5) * z.ledsCount / z.physCount));
              cols[z.physStart + p] = [bytes[v * 3], bytes[v * 3 + 1], bytes[v * 3 + 2]];
            }
          } else {
            cols = new Array(n);
            for (let i = 0; i < n; i++) cols[i] = [bytes[i * 3], bytes[i * 3 + 1], bytes[i * 3 + 2]];
          }
          const order = (this.store.settings.colorOrder || {})[d.key];
          if (order && order !== 'RGB') {
            const ix = [...order].map(ch => 'RGB'.indexOf(ch));
            for (let i = 0; i < cols.length; i++) { const c = cols[i]; if (c) cols[i] = [c[ix[0]], c[ix[1]], c[ix[2]]]; }
          }
          this.client.updateLeds(d.index, cols);
          d.sent = bytes;
        }
      }
    }
    // When an identify-flash ends, put the device back the way the profile wants it.
    for (const d of this.devices) if (d._flashCustom && flashing !== d.key) { d._flashCustom = false; d._applied = null; this.applyModes(); }

    this.frames++;
    if (now - this._fpsT >= 1000) { this.status.fps = this.frames; this.frames = 0; this._fpsT = now; this.emit('status', this.status); }
    if (this.previewEnabled && this.frames % (this.store.settings.fps > 30 ? 2 : 1) === 0) this.emit('frame', frame);
  }
}

function buffersEqual(a, b) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

module.exports = { Engine, zoneKeyOf };
