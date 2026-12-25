// Main-process side of the built-in hardware layer. Starts one device-host worker per driver and
// presents all their devices to the engine as one list with global indexes.
'use strict';
const path = require('path');
const { Worker } = require('worker_threads');
const { EventEmitter } = require('events');
const { DRIVER_FILES, load } = require('./drivers');

class DriverHost extends EventEmitter {
  constructor(file) {
    super();
    this.file = file; this.name = load(file).name || file;
    this.worker = null; this.seq = 0; this.waiters = new Map(); this.busy = new Set();
  }
  start() {
    if (this.worker) return;
    this.worker = new Worker(path.join(__dirname, 'device-host.js'), { workerData: { driver: this.file } });
    this.worker.on('message', m => {
      if (m.type === 'reply') { const w = this.waiters.get(m.id); if (w) { this.waiters.delete(m.id); m.error ? w.reject(new Error(m.error)) : w.resolve(m.data); } }
      else if (m.type === 'idle') this.busy = new Set(m.busy);
      else if (m.type === 'error') this.emit('deviceError', m);
      else if (m.type === 'stats') this.stats = m;
    });
    this.worker.on('error', e => this.emit('error', e));
    this.worker.on('exit', code => {
      this.worker = null;
      this.waiters.forEach(w => w.reject(new Error(`${this.name} driver stopped`))); this.waiters.clear();
      this.emit('exit', code);
    });
  }
  call(type, data = {}, timeout = 20000) {
    this.start();
    const id = ++this.seq;
    return new Promise((resolve, reject) => {
      const t = setTimeout(() => { this.waiters.delete(id); reject(new Error(`${this.name}: ${type} timed out`)); }, timeout);
      this.waiters.set(id, { resolve: v => { clearTimeout(t); resolve(v); }, reject: e => { clearTimeout(t); reject(e); } });
      this.worker.postMessage(Object.assign({ type, id }, data));
    });
  }
  post(msg) { if (this.worker) this.worker.postMessage(msg); }
  stop() { if (!this.worker) return Promise.resolve(); return this.call('close', {}, 2000).catch(() => {}).finally(() => this.worker && this.worker.terminate()); }
}

class NativeBackend extends EventEmitter {
  constructor() {
    super();
    this.connected = false;
    this.hosts = DRIVER_FILES.map(f => {
      const h = new DriverHost(f);
      h.on('error', e => this.emit('error', e));
      h.on('deviceError', m => this.emit('deviceError', m));
      h.on('exit', () => { if (this.connected && !this._stopping) { this.connected = false; this.emit('close'); } });
      return h;
    });
    this.map = []; // global index -> { host, local }
    this.errors = []; this.list = [];
  }
  get drivers() { return this.hosts.map(h => h.name); }
  get stats() { return this.hosts.map(h => Object.assign({ driver: h.name }, h.stats || {})); }

  async connect(settings = {}) {
    this._stopping = false;
    const results = await Promise.all(this.hosts.map(h => h.call('detect', { settings }, 30000).then(r => ({ h, r }), e => ({ h, r: { devices: [], errors: [`${h.name}: ${e.message}`] } }))));
    this.map = []; this.list = []; this.errors = [];
    for (const { h, r } of results) {
      r.devices.forEach((d, local) => { const index = this.map.length; this.map.push({ host: h, local }); this.list.push(Object.assign(d, { index })); });
      this.errors.push(...r.errors);
    }
    this.connected = true;
    return this;
  }

  async disconnect() { this._stopping = true; this.connected = false; await Promise.all(this.hosts.map(h => h.stop())); }

  async getAllControllers() {
    const out = [];
    const per = await Promise.all(this.hosts.map(h => h.worker ? h.call('list') : []));
    this.hosts.forEach((h, hi) => per[hi].forEach((d, local) => {
      const index = this.map.findIndex(m => m.host === h && m.local === local);
      if (index >= 0) out[index] = Object.assign(d, { index });
    }));
    this.list = out.filter(Boolean);
    return JSON.parse(JSON.stringify(this.list));
  }
  _m(i) { return this.map[i]; }
  busy(i) { const m = this._m(i); return !!m && m.host.busy.has(m.local); }
  setCustomMode(i) { const m = this._m(i); return m ? m.host.call('direct', { index: m.local }).catch(() => {}) : Promise.resolve(); }
  updateLeds(i, colors) { const m = this._m(i); if (!m) return; m.host.busy.add(m.local); m.host.post({ type: 'frame', index: m.local, colors }); }
  updateMode(i, mode, opts = {}) { const m = this._m(i); return m ? m.host.call('mode', { index: m.local, mode: { name: mode.name }, opts }).catch(() => {}) : Promise.resolve(); }
  resizeZone(i, zone, count) { const m = this._m(i); return m ? m.host.call('resize', { index: m.local, zone, count }) : Promise.resolve(false); }
}

module.exports = { NativeBackend };
