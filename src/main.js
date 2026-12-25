'use strict';
const { app, BrowserWindow, ipcMain, Tray, Menu, nativeImage, globalShortcut, dialog, desktopCapturer, session, shell, screen } = require('electron');
const path = require('path');
const { Worker } = require('worker_threads');
const fs = require('fs');
const { Store, DEFAULT_KEYBINDS } = require('./store');
const { Engine, zoneKeyOf } = require('./engine');
const FX = require('./effects');
const hardware = require('./hardware');

app.setAppUserModelId('SiR.RGBCommander');
if (!app.requestSingleInstanceLock()) { app.quit(); process.exit(0); }

const ICON = path.join(__dirname, '..', 'assets', 'icon.png');
let win = null, tray = null, store = null, engine = null, quitting = false;

// ---------------- window ----------------
function createWindow(show = true) {
  win = new BrowserWindow({
    width: 1440, height: 900, minWidth: 1120, minHeight: 720, show: false, frame: false,
    backgroundColor: '#0b0c12', icon: ICON, title: 'SiR RGB Commander',
    webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true, nodeIntegration: false, backgroundThrottling: true },
  });
  win.loadFile(path.join(__dirname, 'ui', 'index.html'));
  win.once('ready-to-show', () => { if (show) win.show(); });
  win.on('close', e => {
    if (!quitting && store.settings.closeToTray) { e.preventDefault(); win.hide(); }
  });
  win.on('minimize', () => { if (store.settings.minimizeToTray) win.hide(); });
  win.on('maximize', () => send('win:state', { maximized: true }));
  win.on('unmaximize', () => send('win:state', { maximized: false }));
  // While the window is hidden or minimised the UI stops drawing and the engine stops sending previews.
  const vis = () => { const v = win.isVisible() && !win.isMinimized(); engine.previewEnabled = v; send('win:visible', v); };
  ['show', 'hide', 'minimize', 'restore'].forEach(ev => win.on(ev, vis));
}

function send(ch, data) { if (win && !win.isDestroyed()) win.webContents.send(ch, data); }
function showWindow() { if (!win) createWindow(); win.show(); if (win.isMinimized()) win.restore(); win.focus(); }

// ---------------- tray ----------------
function buildTray() {
  if (!tray) {
    tray = new Tray(nativeImage.createFromPath(ICON).resize({ width: 16, height: 16 }));
    tray.setToolTip('SiR RGB Commander');
    tray.on('click', showWindow);
  }
  const s = store.settings;
  tray.setContextMenu(Menu.buildFromTemplate([
    { label: 'SiR RGB Commander', enabled: false },
    { type: 'separator' },
    { label: s.power ? 'Turn lights off' : 'Turn lights on', click: () => setPower(!s.power) },
    { label: 'Profile', submenu: store.profileNames.map(n => ({ label: n, type: 'radio', checked: n === store.data.activeProfile, click: () => activateProfile(n) })) },
    { label: 'Brightness', submenu: [100, 75, 50, 25, 10].map(b => ({ label: `${b}%`, type: 'radio', checked: store.profile.brightness === b, click: () => setBrightness(b) })) },
    { type: 'separator' },
    { label: 'Open', click: showWindow },
    { label: 'Quit', click: () => { quitting = true; app.quit(); } },
  ]));
}

// ---------------- actions ----------------
function pushState() {
  send('state', fullState());
  if (tray) buildTray();
}

function fullState() {
  return {
    settings: store.settings, activeProfile: store.data.activeProfile, profiles: store.profileNames,
    profile: store.profile, status: engine.status, audio: audioState, keybinds: keybinds(), defaultKeybinds: DEFAULT_KEYBINDS, hotkeyFailures, devices: engine.summary(),
    summaries: Object.fromEntries(Object.entries(store.data.profiles).map(([n, p]) => [n, { global: p.global, brightness: p.brightness, span: p.span, devices: p.devices }])),
  };
}

function activateProfile(name) {
  if (!store.setActive(name)) return;
  engine.applyModes(true);
  pushState();
  send('toast', { text: `Profile: ${name}` });
}

function setPower(on) { store.setSettings({ power: on }); engine.applyModes(true); pushState(); }
function setBrightness(b) { store.updateProfile(p => { p.brightness = Math.max(0, Math.min(100, b)); }); pushState(); }

let hotkeyFailures = [];
function keybinds() { return Object.assign({}, DEFAULT_KEYBINDS, store.settings.keybinds || {}); }
function registerHotkeys() {
  globalShortcut.unregisterAll();
  hotkeyFailures = [];
  if (!store.settings.hotkeys) return;
  const k = keybinds();
  const reg = (action, acc, fn) => {
    if (!acc) return;
    let ok = false;
    try { ok = globalShortcut.register(acc, fn); } catch { ok = false; }
    if (!ok) hotkeyFailures.push(action);
  };
  reg('power', k.power, () => setPower(!store.settings.power));
  reg('brightUp', k.brightUp, () => setBrightness((store.profile.brightness ?? 100) + 10));
  reg('brightDown', k.brightDown, () => setBrightness((store.profile.brightness ?? 100) - 10));
  reg('nextProfile', k.nextProfile, () => cycleProfile(1));
  reg('prevProfile', k.prevProfile, () => cycleProfile(-1));
  if (k.profileDigits) for (let i = 1; i <= 9; i++) reg('profileDigits', `${k.profileDigits}+${i}`, () => { const n = store.profileNames[i - 1]; if (n) activateProfile(n); });
  hotkeyFailures = [...new Set(hotkeyFailures)];
}
function cycleProfile(d) { const n = store.profileNames, i = n.indexOf(store.data.activeProfile); activateProfile(n[(i + d + n.length) % n.length]); }


// Screen sampling for the "Screen Ambient" effect.
let screenSourceId = null;
async function sampleScreen() {
  const sources = await desktopCapturer.getSources({ types: ['screen'], thumbnailSize: { width: 64, height: 36 } });
  const src = sources.find(s => s.display_id === String(screen.getPrimaryDisplay().id)) || sources[0];
  if (!src) return null;
  screenSourceId = src.id;
  const img = src.thumbnail; const { width: w, height: h } = img.getSize();
  if (!w || !h) return null;
  const bmp = img.toBitmap(); // BGRA
  const COLS = 16;
  const cols = Array.from({ length: COLS }, () => [0, 0, 0, 0]);
  const avg = [0, 0, 0];
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const o = (y * w + x) * 4, c = cols[Math.floor(x / w * COLS)];
    c[0] += bmp[o + 2]; c[1] += bmp[o + 1]; c[2] += bmp[o]; c[3]++;
    avg[0] += bmp[o + 2]; avg[1] += bmp[o + 1]; avg[2] += bmp[o];
  }
  const N = w * h;
  return { avg: avg.map(v => v / N), cols: cols.map(c => [c[0] / c[3], c[1] / c[3], c[2] / c[3]]) };
}

// ---------------- IPC ----------------
function setupIpc() {
  ipcMain.handle('state:get', () => fullState());
  ipcMain.handle('effects:list', () => FX.EFFECTS.map(e => ({ id: e.id, name: e.name, category: e.category, icon: e.icon, needs: e.needs || null, params: e.params })));

  ipcMain.handle('win:ctl', (e, a) => {
    if (a === 'min') win.minimize();
    else if (a === 'max') win.isMaximized() ? win.unmaximize() : win.maximize();
    else if (a === 'close') win.close();
    return win.isMaximized();
  });

  ipcMain.handle('profile:setGlobal', (e, g) => { store.updateProfile(p => { p.global = { effect: g.effect, params: g.params }; }); engine.invalidate(); return true; });
  ipcMain.handle('profile:set', (e, patch) => {
    store.updateProfile(p => { for (const k of ['brightness', 'span']) if (k in patch) p[k] = patch[k]; });
    engine.invalidate(); pushState(); return true;
  });
  ipcMain.handle('device:set', (e, { key, patch }) => {
    store.updateProfile(p => { p.devices[key] = Object.assign({}, p.devices[key], patch); });
    engine.applyModes(); engine.invalidate(); pushState(); return true;
  });
  ipcMain.handle('zone:set', (e, { key, patch }) => {
    store.updateProfile(p => { p.zones[key] = Object.assign({}, p.zones[key], patch); });
    engine.invalidate(); pushState(); return true;
  });
  ipcMain.handle('zone:resize', async (e, { deviceKey, zone, count }) => {
    const zk = `${deviceKey}::${zone}`;
    if (count === null || count === undefined || count === '') delete store.settings.zoneSizes[zk]; else store.settings.zoneSizes[zk] = Number(count);
    store.save();
    await engine.refreshDevices();
    pushState(); return true;
  });
  ipcMain.handle('device:identify', (e, key) => { engine.identify(key); return true; });

  ipcMain.handle('profiles:activate', (e, n) => { activateProfile(n); return true; });
  ipcMain.handle('profiles:create', (e, { name, copyFrom }) => { const n = store.createProfile(name, copyFrom); activateProfile(n); return n; });
  ipcMain.handle('profiles:rename', (e, { from, to }) => { const ok = store.renameProfile(from, to); pushState(); registerHotkeys(); return ok; });
  ipcMain.handle('profiles:delete', (e, n) => { const ok = store.deleteProfile(n); engine.applyModes(true); pushState(); return ok; });
  ipcMain.handle('profiles:move', (e, { name, dir }) => {
    const names = store.profileNames, i = names.indexOf(name), j = i + dir;
    if (i < 0 || j < 0 || j >= names.length) return false;
    [names[i], names[j]] = [names[j], names[i]];
    const out = {}; names.forEach(n => { out[n] = store.data.profiles[n]; });
    store.data.profiles = out; store.save(); pushState(); return true;
  });
  ipcMain.handle('profiles:export', async (e, n) => {
    const r = await dialog.showSaveDialog(win, { title: 'Export profile', defaultPath: `${n}.sirgb.json`, filters: [{ name: 'SiR RGB profile', extensions: ['json'] }] });
    if (r.canceled) return false;
    fs.writeFileSync(r.filePath, JSON.stringify({ app: 'SiR RGB Commander', name: n, profile: store.data.profiles[n] }, null, 2));
    return true;
  });
  ipcMain.handle('profiles:import', async () => {
    const r = await dialog.showOpenDialog(win, { title: 'Import profile', properties: ['openFile'], filters: [{ name: 'SiR RGB profile', extensions: ['json'] }] });
    if (r.canceled || !r.filePaths[0]) return null;
    const d = JSON.parse(fs.readFileSync(r.filePaths[0], 'utf8'));
    const n = store.importProfile(d.name || path.basename(r.filePaths[0]).replace(/\..*$/, ''), d.profile || d);
    pushState(); return n;
  });

  ipcMain.handle('power:set', (e, on) => { setPower(on); return true; });

  ipcMain.handle('settings:set', (e, patch) => {
    const prev = { ...store.settings };
    store.setSettings(patch);
    if ('fps' in patch) engine.setFps();
    if ('hotkeys' in patch || 'keybinds' in patch) registerHotkeys();
    if ('colorOrder' in patch) engine.devices.forEach(d => { d.sent = null; });
    if ('audioDevice' in patch && audioState.active !== undefined && engine._needs.audio) audioCtl(true, true);
    if ('audioGain' in patch && audioWorker) audioWorker.postMessage({ type: 'gain', gain: store.settings.audioGain });
    if ('launchAtLogin' in patch || 'startMinimized' in patch) applyLoginItem();
    pushState(); return true;
  });
  ipcMain.handle('hotkeys:suspend', (e, on) => { if (on) globalShortcut.unregisterAll(); else registerHotkeys(); pushState(); return true; });
  ipcMain.handle('devices:rescan', () => { engine.connect(); return true; });

  ipcMain.handle('hardware:scan', async () => {
    try { return await hardware.scan(engine.summary()); } catch (e) { return { error: e.message, items: [], conflicts: [] }; }
  });
  ipcMain.handle('conflicts', () => hardware.conflictsOnly());
  ipcMain.handle('shell:open', (e, url) => { if (/^https:\/\//.test(url)) shell.openExternal(url); });
  ipcMain.handle('config:folder', () => shell.openPath(app.getPath('userData')));

  ipcMain.handle('audio:devices', () => audioCall('list'));
}

// ---------------- audio capture worker ----------------
let audioWorker = null, audioSeq = 0, audioState = { active: false }, audioLvlT = 0;
const audioWaiters = new Map();
function audioStartWorker() {
  if (audioWorker) return;
  audioWorker = new Worker(path.join(__dirname, 'audio-capture.js'));
  audioWorker.on('message', msg => {
    if (msg.type === 'audio') { engine.setAudio(msg.data); const n = Date.now(); if (n - audioLvlT > 50) { audioLvlT = n; send('audioLevel', msg.data.level); } }
    else if (msg.type === 'state') { audioState = msg; send('audioState', msg); if (msg.error) send('toast', { text: 'Audio capture: ' + msg.error, kind: 'error' }); }
    else if (msg.type === 'list') { const w = audioWaiters.get(msg.id); if (w) { audioWaiters.delete(msg.id); w(msg.error ? { error: msg.error } : msg.data); } }
  });
  audioWorker.on('error', e => { console.error('audio worker', e); send('toast', { text: 'Audio capture stopped: ' + e.message, kind: 'error' }); });
  audioWorker.on('exit', () => { audioWorker = null; audioState = { active: false }; send('audioState', audioState); });
  audioWorker.postMessage({ type: 'gain', gain: store.settings.audioGain });
}
function audioCall(type) { audioStartWorker(); const id = ++audioSeq; return new Promise(r => { audioWaiters.set(id, r); audioWorker.postMessage({ type, id }); setTimeout(() => { if (audioWaiters.delete(id)) r({ error: 'timed out' }); }, 5000); }); }
function audioCtl(on) {
  if (on) { audioStartWorker(); audioWorker.postMessage({ type: 'start', device: store.settings.audioDevice || 'default-output' }); }
  else if (audioWorker) audioWorker.postMessage({ type: 'stop' });
}

function applyLoginItem() {
  app.setLoginItemSettings({ openAtLogin: !!store.settings.launchAtLogin, args: store.settings.startMinimized ? ['--hidden'] : [] });
}

// ---------------- boot ----------------
app.whenReady().then(() => {
  store = new Store(app.getPath('userData'));
  engine = new Engine(store);
  engine.screenSampler = sampleScreen;
  engine.on('status', s => send('status', s));
  engine.on('devices', () => pushState());
  engine.on('frame', f => send('frame', f));
  // Diagnostics file (CPU per driver thread), refreshed every 10 s: %APPDATA%\SiR RGB Commander\diagnostics.json
  let cpuPrev = process.cpuUsage(), cpuT = Date.now();
  setInterval(() => {
    const u = process.cpuUsage(cpuPrev), now = Date.now(); cpuPrev = process.cpuUsage();
    const mainPct = +(((u.user + u.system) / 1000) / (now - cpuT) * 100).toFixed(1); cpuT = now;
    const d = { at: new Date().toISOString(), visible: !!(win && win.isVisible() && !win.isMinimized()), processCpuPctOfOneCore: mainPct, fps: engine.status.fps, drivers: engine.client && engine.client.stats };
    fs.writeFile(path.join(app.getPath('userData'), 'diagnostics.json'), JSON.stringify(d, null, 1), () => {});
  }, 10000).unref();
  // Native audio capture (any playback or recording device) for the audio-reactive effects.
  engine.on('needAudio', on => audioCtl(on));

  setupIpc();
  const hidden = process.argv.includes('--hidden') || store.settings.startMinimized;
  createWindow(!hidden);
  buildTray();
  registerHotkeys();
  engine.start();

  // Developer aid: SIRGB_SNAPSHOT=<dir> saves screenshots of each view, then quits.
  if (process.env.SIRGB_SNAPSHOT) {
    const dir = process.env.SIRGB_SNAPSHOT;
    win.webContents.on('console-message', (e) => console.log('[renderer]', e.level, e.message, e.lineNumber));
    const views = (process.env.SIRGB_VIEWS || 'lighting,devices,profiles,hardware,settings').split(',');
    setTimeout(async () => {
      if (process.env.SIRGB_EVAL) console.log('[eval]', JSON.stringify(await win.webContents.executeJavaScript(process.env.SIRGB_EVAL)));
      for (const v of views) {
        await win.webContents.executeJavaScript(`document.querySelector('.nav[data-view="${v}"]').click()`);
        await new Promise(r => setTimeout(r, v === 'hardware' ? 9000 : 1500));
        const img = await win.webContents.capturePage();
        fs.writeFileSync(path.join(dir, `view-${v}.png`), img.toPNG());
      }
      quitting = true; app.quit();
    }, 4000);
  }
});

app.on('second-instance', showWindow);
app.on('before-quit', () => { quitting = true; });
app.on('will-quit', async e => {
  globalShortcut.unregisterAll();
  if (audioWorker) { audioWorker.terminate(); audioWorker = null; }
  if (engine && !engine._stopped) {
    e.preventDefault();
    engine._stopped = true;
    store.save(true);
    await engine.stop(store.settings.onExit);
    app.quit();
  }
});
app.on('window-all-closed', () => { /* stay in tray */ });
