// Persistent settings + lighting profiles (JSON in the user's AppData folder).
'use strict';
const fs = require('fs');
const path = require('path');
const FX = require('./effects');

const DEFAULT_SETTINGS = {
  fps: 30,
  power: true,
  launchAtLogin: false,
  startMinimized: false,
  closeToTray: true,
  minimizeToTray: false,
  hotkeys: true,
  keybinds: {},   // action -> Electron accelerator ('' = unbound); missing keys use DEFAULT_KEYBINDS
  audioDevice: 'default-output', // 'default-output' | 'out:<endpoint id>' | 'in:<endpoint id>'
  audioGain: 100,
  onExit: 'keep', // keep | off | hardware
  colorOrder: {}, // deviceKey -> 'GRB' etc. (channel order the hardware expects)
  zoneSizes: {},  // "<deviceKey>::<zone>" -> LED count for resizable (ARGB) headers
  accent: '#7c5cff',
};

const DEFAULT_KEYBINDS = {
  power: 'CommandOrControl+Alt+L',
  brightUp: 'CommandOrControl+Alt+Up',
  brightDown: 'CommandOrControl+Alt+Down',
  nextProfile: 'CommandOrControl+Alt+Right',
  prevProfile: 'CommandOrControl+Alt+Left',
  profileDigits: 'CommandOrControl+Alt', // + 1..9 jumps to that profile
};

const effect = (id, params = {}) => ({ effect: id, params: Object.assign(FX.defaults(id), params) });

function makeProfile(globalEffect, brightness = 100, span = true) {
  return { brightness, span, global: globalEffect, devices: {}, zones: {} };
}

const DEFAULT_PROFILES = {
  'Rainbow': makeProfile(effect('rainbowWave')),
  'Cyber': makeProfile(effect('colorWave', { colors: ['#ff0080', '#7a00ff', '#00e0ff'], speed: 35 })),
  'Aurora Night': makeProfile(effect('aurora'), 70),
  'Music': makeProfile(effect('audioSpectrum')),
  'Static White': makeProfile(effect('static', { color: '#ffffff' }), 60),
};

class Store {
  constructor(dir) {
    this.file = path.join(dir, 'config.json');
    this.data = { settings: { ...DEFAULT_SETTINGS }, activeProfile: 'Rainbow', profiles: JSON.parse(JSON.stringify(DEFAULT_PROFILES)) };
    try {
      const d = JSON.parse(fs.readFileSync(this.file, 'utf8'));
      this.data.settings = Object.assign({}, DEFAULT_SETTINGS, d.settings);
      if (d.profiles && Object.keys(d.profiles).length) this.data.profiles = d.profiles;
      if (d.activeProfile && this.data.profiles[d.activeProfile]) this.data.activeProfile = d.activeProfile;
      else this.data.activeProfile = Object.keys(this.data.profiles)[0];
    } catch { /* first run */ }
    this._t = null;
  }

  get settings() { return this.data.settings; }
  get profile() { return this.data.profiles[this.data.activeProfile]; }
  get profileNames() { return Object.keys(this.data.profiles); }

  save(now = false) {
    clearTimeout(this._t);
    const write = () => {
      try {
        fs.mkdirSync(path.dirname(this.file), { recursive: true });
        fs.writeFileSync(this.file + '.tmp', JSON.stringify(this.data, null, 2));
        fs.renameSync(this.file + '.tmp', this.file);
      } catch (e) { console.error('save failed', e); }
    };
    if (now) write(); else this._t = setTimeout(write, 400);
  }

  setSettings(patch) { Object.assign(this.data.settings, patch); this.save(); }

  setActive(name) { if (this.data.profiles[name]) { this.data.activeProfile = name; this.save(); return true; } return false; }

  updateProfile(mutator) { mutator(this.profile); this.save(); }

  createProfile(name, copyFrom) {
    name = this.uniqueName(name);
    const src = copyFrom && this.data.profiles[copyFrom];
    this.data.profiles[name] = src ? JSON.parse(JSON.stringify(src)) : makeProfile(effect('rainbowWave'));
    this.save();
    return name;
  }

  renameProfile(oldName, newName) {
    newName = String(newName || '').trim();
    if (!newName || !this.data.profiles[oldName] || this.data.profiles[newName]) return false;
    const out = {};
    for (const [k, v] of Object.entries(this.data.profiles)) out[k === oldName ? newName : k] = v;
    this.data.profiles = out;
    if (this.data.activeProfile === oldName) this.data.activeProfile = newName;
    this.save();
    return true;
  }

  deleteProfile(name) {
    if (Object.keys(this.data.profiles).length <= 1) return false;
    delete this.data.profiles[name];
    if (this.data.activeProfile === name) this.data.activeProfile = Object.keys(this.data.profiles)[0];
    this.save();
    return true;
  }

  importProfile(name, data) {
    if (!data || typeof data !== 'object' || !data.global) throw new Error('Not a SiR RGB Commander profile');
    name = this.uniqueName(name);
    this.data.profiles[name] = Object.assign(makeProfile(effect('rainbowWave')), data);
    this.save();
    return name;
  }

  uniqueName(base) {
    base = String(base || 'Profile').trim() || 'Profile';
    let n = base, i = 2;
    while (this.data.profiles[n]) n = `${base} ${i++}`;
    return n;
  }
}

module.exports = { Store, DEFAULT_SETTINGS, DEFAULT_KEYBINDS };
