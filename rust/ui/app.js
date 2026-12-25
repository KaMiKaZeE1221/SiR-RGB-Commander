/* SiR RGB Commander – renderer */
(function () {
  'use strict';
  const FX = window.SiREffects;
  const api = window.rgb;
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const clone = o => JSON.parse(JSON.stringify(o ?? null));
  const debounce = (fn, ms) => { let t; return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); }; };

  const PRESETS = ['#ff0000', '#ff5a00', '#ffb000', '#ffee00', '#7dff00', '#00ff50', '#00ffd0', '#00b4ff', '#0040ff', '#6a00ff', '#c000ff', '#ff00c8', '#ff0060', '#ffffff'];
  const TYPE_ICON = { Motherboard: '▦', DRAM: '▥', GPU: '▣', Cooler: '✲', 'LED Strip': '┅', Keyboard: '⌨', Mouse: '🖱', Mousemat: '▭', Headset: '🎧', Speaker: '🔊', Light: '💡', Case: '▯', Gamepad: '🎮', Storage: '▤' };
  const MODE_FLAGS = { SPEED: 1, DIR_LR: 2, DIR_UD: 4, DIR_HV: 8, BRIGHTNESS: 16, PER_LED: 32, SPECIFIC: 64, RANDOM: 128 };
  const DIRS = [['0', 'Left'], ['1', 'Right'], ['2', 'Up'], ['3', 'Down'], ['4', 'Horizontal'], ['5', 'Vertical']];

  const S = {
    st: null, view: 'lighting', target: 'global', cat: 'All', frame: {}, hw: null,
    paramsSig: '', devicesSig: '', stageSig: '', galleryTiles: [], profileTiles: [],
  };
  const prof = () => S.st.profile;
  const devices = () => S.st.devices || [];
  const zoneKey = (d, z) => `${d.key}::${z.name}`;
  const devCfg = d => Object.assign({ mode: d.perLed ? 'software' : 'hardware', brightness: 100, balance: [100, 100, 100], reverse: false, hw: null }, prof().devices[d.key]);

  // ---------------------------------------------------------------- utils
  function toast(text, kind) {
    const el = document.createElement('div');
    el.className = 'toast ' + (kind || '');
    el.textContent = text;
    $('#toasts').appendChild(el);
    setTimeout(() => { el.style.opacity = '0'; el.style.transition = '.3s'; setTimeout(() => el.remove(), 300); }, 2600);
  }

  function modal(title, bodyHtml, actions) {
    return new Promise(resolve => {
      $('#modalTitle').textContent = title;
      $('#modalBody').innerHTML = bodyHtml;
      const box = $('#modalActions'); box.innerHTML = '';
      actions.forEach(a => {
        const b = document.createElement('button');
        b.className = a.cls || 'ghost'; b.textContent = a.label;
        b.onclick = () => { $('#modal').classList.add('hidden'); resolve(a.value === 'input' ? $('#modalBody input')?.value : a.value); };
        box.appendChild(b);
      });
      $('#modal').classList.remove('hidden');
      const inp = $('#modalBody input');
      if (inp) { inp.focus(); inp.select(); inp.onkeydown = e => { if (e.key === 'Enter') box.lastChild.click(); if (e.key === 'Escape') box.firstChild.click(); }; }
    });
  }
  const prompt = (title, value, ok = 'Save') => modal(title, `<input type="text" value="${esc(value)}" maxlength="40">`, [{ label: 'Cancel', value: null }, { label: ok, cls: 'primary', value: 'input' }]);
  const confirmBox = (title, text, ok = 'Delete') => modal(title, `<p>${esc(text)}</p>`, [{ label: 'Cancel', value: false }, { label: ok, cls: 'danger', value: true }]);

  function fillRange(el) {
    const min = +el.min || 0, max = +el.max || 100;
    el.style.setProperty('--p', ((el.value - min) / (max - min || 1)) * 100 + '%');
  }
  document.addEventListener('input', e => { if (e.target.type === 'range') fillRange(e.target); });
  const fillRanges = root => $$('input[type=range]', root).forEach(fillRange);

  function setupCanvas(cv) {
    const r = window.devicePixelRatio || 1;
    const w = cv.clientWidth, h = cv.clientHeight;
    if (cv.width !== Math.round(w * r) || cv.height !== Math.round(h * r)) { cv.width = Math.round(w * r); cv.height = Math.round(h * r); }
    const c = cv.getContext('2d'); c.setTransform(r, 0, 0, r, 0, 0);
    return { c, w, h };
  }

  // A strip preview of an effect (used in gallery + profile cards)
  function drawStrip(cv, colors) {
    const { c, w, h } = setupCanvas(cv);
    if (!w) return;
    c.fillStyle = '#07080d'; c.fillRect(0, 0, w, h);
    const n = colors.length, cw = w / n;
    for (let i = 0; i < n; i++) {
      const col = colors[i];
      c.fillStyle = `rgb(${col[0] | 0},${col[1] | 0},${col[2] | 0})`;
      c.fillRect(i * cw, 0, cw + 0.6, h);
    }
    const g = c.createLinearGradient(0, 0, 0, h);
    g.addColorStop(0, 'rgba(255,255,255,.08)'); g.addColorStop(.5, 'rgba(0,0,0,0)'); g.addColorStop(1, 'rgba(0,0,0,.45)');
    c.fillStyle = g; c.fillRect(0, 0, w, h);
  }

  // Synthetic audio so reactive effects animate in previews.
  function fakeAudio(t) {
    const beat = Math.floor(t * 2);
    const pulse = Math.exp(-((t * 2) % 1) * 5);
    const bands = Array.from({ length: 16 }, (_, i) => Math.max(0, (0.75 - i / 22) * (0.55 + 0.45 * Math.sin(t * 3 + i * 0.9)) * (0.6 + 0.4 * pulse)));
    return { bands: Float32Array.from(bands), level: 0.35 + 0.45 * pulse, bass: pulse, mid: 0.4 + 0.2 * Math.sin(t * 2), treble: 0.3, beatId: beat };
  }
  function fakeScreen(t) {
    const cols = Array.from({ length: 16 }, (_, i) => FX.hsv(i / 24 + t * 0.03, 0.7, 0.9));
    return { avg: FX.hsv(t * 0.03, 0.6, 0.8), cols };
  }

  // ---------------------------------------------------------------- title bar & nav
  function bindChrome() {
    $$('.win-ctl button').forEach(b => b.onclick = () => api.invoke('win:ctl', b.dataset.win));
    $$('.nav').forEach(b => b.onclick = () => showView(b.dataset.view));
    $('#powerBtn').onclick = () => api.invoke('power:set', !S.st.settings.power);
    const mb = $('#masterBright');
    const sendBright = debounce(v => api.invoke('profile:set', { brightness: v }), 60);
    mb.oninput = () => { $('#masterBrightVal').textContent = mb.value + '%'; prof().brightness = +mb.value; sendBright(+mb.value); };
    $('#profileQuick').onchange = e => api.invoke('profiles:activate', e.target.value);
    $('#spanToggle').onchange = e => api.invoke('profile:set', { span: e.target.checked });
    $('#connBox').onclick = () => showView('settings');
    $('#resetParams').onclick = resetParams;
    $('#rescanDevices').onclick = () => { api.invoke('devices:rescan'); toast('Rescanning devices…'); };
    $('#newProfile').onclick = newProfile;
    $('#importProfile').onclick = async () => { const n = await api.invoke('profiles:import'); if (n) toast(`Imported “${n}”`); };
    $('#scanHw').onclick = () => scanHardware(true);
    $('#exportHw').onclick = exportDevices;
    $('#reportHw').onclick = reportDevice;
    document.querySelector('.titlebar').addEventListener('dblclick', e => { if (e.target.closest('.title-right,.profile-pill')) return; api.invoke('win:ctl', 'max'); });
  }

  function showView(v) {
    S.view = v;
    $$('.nav').forEach(b => b.classList.toggle('active', b.dataset.view === v));
    $$('.view').forEach(s => s.classList.toggle('active', s.id === 'view-' + v));
    if (v === 'devices') renderDevices(true);
    if (v === 'profiles') renderProfiles();
    if (v === 'settings') renderSettings();
    if (v === 'hardware') scanHardware(false);
  }

  function renderHeader() {
    const st = S.st;
    $('#profileName').textContent = st.activeProfile;
    const kb = st.keybinds || {}, on = st.settings.hotkeys;
    const txt = a => (a || '').replace(/CommandOrControl/g, 'Ctrl').replace(/Super/g, 'Win');
    $('#powerBtn').title = `Lights on / off${on && kb.power ? ` (${txt(kb.power)})` : ''}`;
    $('#profilePill').title = `Active profile${on && kb.nextProfile ? ` (${txt(kb.prevProfile)} / ${txt(kb.nextProfile)})` : ''}`;
    $('.master-bright').title = `Master brightness${on && kb.brightUp ? ` (${txt(kb.brightUp)} / ${txt(kb.brightDown)})` : ''}`;
    $('#sbHint').textContent = on && kb.power ? `${txt(kb.power)} toggles lights` : '';
    $('#profileQuick').innerHTML = st.profiles.map(n => `<option ${n === st.activeProfile ? 'selected' : ''}>${esc(n)}</option>`).join('');
    const mb = $('#masterBright');
    if (document.activeElement !== mb) { mb.value = prof().brightness ?? 100; fillRange(mb); $('#masterBrightVal').textContent = mb.value + '%'; }
    $('#powerBtn').classList.toggle('on', !!st.settings.power);
    $('#spanToggle').checked = !!prof().span;
    renderStatus(st.status);
    const leds = devices().reduce((a, d) => a + d.ledCount, 0);
    $('#sbDevices').textContent = `${devices().length} device${devices().length === 1 ? '' : 's'}`;
    $('#sbLeds').textContent = `${leds} LEDs`;
    document.documentElement.style.setProperty('--accent', st.settings.accent || '#7c5cff');
  }

  function renderStatus(s) {
    if (!s) return;
    const box = $('#connBox');
    box.classList.toggle('ok', s.connected); box.classList.toggle('bad', !s.connected && !s.connecting);
    $('#connTitle').textContent = s.connected ? 'Connected' : s.connecting ? 'Connecting…' : 'Disconnected';
    $('#connSub').textContent = s.connected ? `Built-in drivers · ${(s.drivers || []).length} loaded` : (s.error || 'Scanning hardware…');
    $('#sbFps').textContent = `${s.fps || 0} fps`;
    if (S.st) S.st.status = s;
  }

  // ---------------------------------------------------------------- stage (live preview)
  function renderStage() {
    const sig = JSON.stringify([S.st.status.connected, devices().map(d => [d.key, d.ledCount, d.zones.map(z => z.count), devCfg(d).mode, devCfg(d).hw?.mode])]);
    if (sig === S.stageSig) return;
    S.stageSig = sig;
    const st = $('#stage');
    if (!S.st.status.connected) {
      st.innerHTML = `<div class="dev-card" style="max-width:none;cursor:default;align-items:center;justify-content:center;text-align:center;gap:10px">
        <b style="font-size:15px">${S.st.status.connecting ? 'Scanning your hardware…' : 'Hardware not available'}</b>
        <p>${esc(S.st.status.error || 'Looking for ASUS Aura, MSI GPU, Logitech and Creative lighting controllers.')}</p>
        <div class="row"><button class="ghost" id="retryScan">Scan again</button></div></div>`;
      $('#retryScan').onclick = () => api.invoke('devices:rescan');
      return;
    }
    if (!devices().length) { st.innerHTML = `<div class="dev-card" style="max-width:none;align-items:center;justify-content:center"><p>No supported RGB devices were found.</p></div>`; return; }
    st.innerHTML = devices().map(d => {
      const cfg = devCfg(d);
      const mode = cfg.mode === 'software' ? '<span class="dc-mode sw">Effects</span>' : cfg.mode === 'hardware' ? `<span class="dc-mode">HW · ${esc(cfg.hw?.mode || d.modes.find(m => !/direct/i.test(m.name))?.name || '')}</span>` : '<span class="dc-mode">Not controlled</span>';
      return `<div class="dev-card" data-key="${esc(d.key)}"><div class="dc-glow"></div>
        <div class="dc-head"><div style="min-width:0"><div class="dc-type">${esc(d.type)} · ${esc(d.vendor)}</div><div class="dc-name">${esc(d.name)}</div></div>${mode}</div>
        <canvas data-index="${d.index}"></canvas></div>`;
    }).join('');
    $$('.dev-card', st).forEach(c => c.onclick = () => {
      const d = devices().find(x => x.key === c.dataset.key); if (!d) return;
      if (devCfg(d).mode !== 'software') { showView('devices'); return; }
      const z = d.zones.find(z => z.count > 0); if (z) selectTarget(zoneKey(d, z));
    });
  }

  function drawStage() {
    $$('#stage canvas').forEach(cv => {
      const d = devices().find(x => x.index === +cv.dataset.index); if (!d) return;
      const { c, w, h } = setupCanvas(cv); if (!w) return;
      c.clearRect(0, 0, w, h);
      const buf = S.frame[d.index];
      const live = devCfg(d).mode === 'software' && S.st.settings.power;
      const zones = d.zones.filter(z => z.count > 0);
      const rowH = h / Math.max(1, zones.length);
      let gr = 0, gg = 0, gb = 0, gn = 0;
      zones.forEach((z, zi) => {
        const y0 = zi * rowH;
        c.fillStyle = '#5d647d'; c.font = '10px Segoe UI'; c.textBaseline = 'top';
        c.fillText(`${z.name} · ${z.count}`, 0, y0 + 2);
        const n = z.count, avail = w - 4;
        const size = Math.max(3, Math.min(16, avail / n - 3));
        const gap = n > 1 ? Math.min(size * 0.9 + 3, (avail - size) / (n - 1)) : 0;
        const total = size + gap * (n - 1);
        const x0 = (w - total) / 2, cy = y0 + 14 + (rowH - 14) / 2;
        for (let i = 0; i < n; i++) {
          let r = 30, g = 33, b = 45;
          if (live && buf) { const o = (z.start + i) * 3; r = buf[o]; g = buf[o + 1]; b = buf[o + 2]; gr += r; gg += g; gb += b; gn++; }
          const lit = r + g + b > 30;
          c.shadowColor = `rgb(${r},${g},${b})`; c.shadowBlur = lit ? size * 1.4 : 0;
          c.fillStyle = `rgb(${Math.max(r, 22)},${Math.max(g, 24)},${Math.max(b, 34)})`;
          c.beginPath();
          if (size >= 9) c.roundRect(x0 + i * gap, cy - size / 2, size, size, 3); else c.arc(x0 + i * gap + size / 2, cy, size / 2, 0, Math.PI * 2);
          c.fill();
        }
        c.shadowBlur = 0;
      });
      const glow = cv.parentElement.querySelector('.dc-glow');
      if (glow) glow.style.background = gn ? `rgb(${gr / gn | 0},${gg / gn | 0},${gb / gn | 0})` : 'transparent';
    });
  }

  // ---------------------------------------------------------------- target list
  function renderTargets() {
    const p = prof();
    const g = p.global;
    let html = `<div class="tgt global ${S.target === 'global' ? 'sel' : ''}" data-t="global"><div class="sw"></div><div class="ti"><b>All synced zones</b><small>${esc(FX.byId[g.effect]?.name || g.effect)}${p.span ? ' · spanning' : ''}</small></div></div>`;
    for (const d of devices()) {
      const cfg = devCfg(d);
      const ctl = cfg.mode === 'software';
      html += `<div class="tgt-group"><span>${esc(d.name)}</span><span>${ctl ? '' : cfg.mode === 'hardware' ? 'HW mode' : 'off'}</span></div>`;
      for (const z of d.zones) {
        const zk = zoneKey(d, z), zc = p.zones[zk] || { source: 'sync' };
        const src = zc.source || 'sync';
        const sub = z.count === 0 ? 'No LEDs configured' : `${z.count} LED${z.count > 1 ? 's' : ''}` + (src === 'custom' ? ' · ' + (FX.byId[zc.effect]?.name || '') : '');
        html += `<div class="tgt ${S.target === zk ? 'sel' : ''} ${!ctl || !z.count ? 'disabled' : ''}" data-t="${esc(zk)}" data-dev="${esc(d.key)}">
          <div class="sw" style="${zoneSwatch(d, z)}"></div><div class="ti"><b>${esc(z.name)}</b><small>${sub}</small></div>
          ${ctl && z.count ? `<span class="src ${src}">${src}</span>` : ''}</div>`;
      }
    }
    $('#targetList').innerHTML = html;
    $$('#targetList .tgt').forEach(el => el.onclick = () => {
      if (el.classList.contains('disabled')) { showView('devices'); return; }
      selectTarget(el.dataset.t);
    });
  }
  function zoneSwatch(d, z) {
    const zc = prof().zones[zoneKey(d, z)];
    if (zc?.source === 'off') return 'background:#1a1d29';
    const eff = zc?.source === 'custom' ? zc : prof().global;
    const cols = eff.params?.colors || (eff.params?.color ? [eff.params.color] : null);
    return cols ? `background:linear-gradient(135deg,${cols.join(',')}${cols.length === 1 ? ',' + cols[0] : ''})` : '';
  }

  function selectTarget(t) { S.target = t; S.paramsSig = ''; renderTargets(); renderParams(); markGallery(); }

  function targetInfo() {
    const p = prof();
    if (S.target === 'global') return { kind: 'global', source: 'custom', effect: p.global.effect, params: p.global.params };
    const zc = p.zones[S.target];
    if (!zc) {
      // target vanished (device unplugged)? fall back to global
      const exists = devices().some(d => d.zones.some(z => zoneKey(d, z) === S.target));
      if (!exists) { S.target = 'global'; return targetInfo(); }
    }
    const z = zc || { source: 'sync' };
    return { kind: 'zone', source: z.source || 'sync', effect: z.effect || p.global.effect, params: z.params || clone(p.global.params) };
  }

  // ---------------------------------------------------------------- gallery
  function renderGallery() {
    const cats = ['All', ...new Set(FX.EFFECTS.map(e => e.category))];
    $('#catTabs').innerHTML = cats.map(c => `<button class="${c === S.cat ? 'on' : ''}" data-c="${c}">${c}</button>`).join('');
    $$('#catTabs button').forEach(b => b.onclick = () => { S.cat = b.dataset.c; renderGallery(); });
    const list = FX.EFFECTS.filter(e => S.cat === 'All' || e.category === S.cat);
    $('#gallery').innerHTML = list.map(e => `<button class="fx" data-id="${e.id}"><canvas></canvas>${e.needs ? `<span class="fx-tag">${e.needs === 'audio' ? '♪ AUDIO' : e.needs === 'screen' ? 'SCREEN' : 'CPU'}</span>` : ''}<div class="fx-l"><span>${e.icon}</span><b>${esc(e.name)}</b></div></button>`).join('');
    S.galleryTiles = $$('#gallery .fx').map(el => ({ el, cv: $('canvas', el), id: el.dataset.id, inst: FX.instance(el.dataset.id, 36), p: FX.resolve(el.dataset.id, FX.defaults(el.dataset.id)) }));
    $$('#gallery .fx').forEach(el => el.onclick = () => chooseEffect(el.dataset.id));
    markGallery();
  }
  function markGallery() {
    const ti = targetInfo();
    $$('#gallery .fx').forEach(el => el.classList.toggle('sel', ti.source === 'custom' && el.dataset.id === ti.effect));
  }

  // Keep compatible settings (colors, speed…) when switching effects.
  function carryParams(fromId, fromParams, toId) {
    const out = FX.defaults(toId);
    const from = FX.byId[fromId], to = FX.byId[toId];
    if (!from || !to) return out;
    for (const tp of to.params) {
      const fp = from.params.find(x => x.key === tp.key && x.type === tp.type);
      if (fp && fromParams && fromParams[tp.key] !== undefined && ['colors', 'speed', 'reverse', 'sensitivity'].includes(tp.key)) out[tp.key] = clone(fromParams[tp.key]);
    }
    return out;
  }

  function chooseEffect(id) {
    const ti = targetInfo();
    const params = carryParams(ti.effect, ti.params, id);
    if (ti.kind === 'global') {
      prof().global = { effect: id, params };
      api.invoke('profile:setGlobal', prof().global);
    } else {
      prof().zones[S.target] = { source: 'custom', effect: id, params };
      api.invoke('zone:set', { key: S.target, patch: prof().zones[S.target] });
    }
    S.paramsSig = '';
    renderParams(); renderTargets(); markGallery();
  }

  // ---------------------------------------------------------------- params
  function renderParams(force) {
    const ti = targetInfo();
    const sig = JSON.stringify([S.target, ti.source, ti.effect]);
    if (!force && sig === S.paramsSig) return;
    S.paramsSig = sig;
    const def = FX.byId[ti.effect];
    const list = $('#paramList');
    list.innerHTML = '';
    let head = '';
    if (ti.kind === 'zone') {
      head = `<div class="seg" id="zoneSrc">${['sync', 'custom', 'off'].map(s => `<button data-s="${s}" class="${ti.source === s ? 'on accent' : ''}">${s === 'sync' ? 'Follow sync' : s === 'custom' ? 'Own effect' : 'Off'}</button>`).join('')}</div>`;
    }
    $('#paramTitle').textContent = ti.kind === 'global' ? 'Sync effect' : S.target.split('::')[1];
    const note = $('#paramNote');
    note.classList.add('hidden');
    if (head) { const h = document.createElement('div'); h.innerHTML = head; list.appendChild(h.firstChild); $$('#zoneSrc button').forEach(b => b.onclick = () => setZoneSource(b.dataset.s)); }

    if (ti.kind === 'zone' && ti.source !== 'custom') {
      const p = document.createElement('p');
      p.textContent = ti.source === 'sync' ? `This zone follows the synced effect (${FX.byId[prof().global.effect]?.name}). Pick an effect in the gallery to give it its own.` : 'This zone is turned off.';
      list.appendChild(p);
      return;
    }
    if (!def) return;
    if (def.needs === 'audio') { note.innerHTML = '<div id="audioSrc" class="audio-src"></div>'; note.classList.remove('hidden'); renderAudioPicker(); }
    if (def.needs === 'screen') { note.textContent = 'Samples your primary monitor at low resolution, about 15 times a second.'; note.classList.remove('hidden'); }
    const title = document.createElement('div');
    title.innerHTML = `<div style="display:flex;align-items:center;gap:10px"><span style="font-size:22px">${def.icon}</span><div><b style="font-size:15px">${esc(def.name)}</b><br><small style="color:var(--text3)">${esc(def.category)}</small></div></div>`;
    list.appendChild(title.firstChild);
    def.params.forEach(pd => list.appendChild(buildParam(pd, ti.params[pd.key] !== undefined ? ti.params[pd.key] : pd.default, v => setParam(pd.key, v))));
    fillRanges(list);
  }

  const commitParams = debounce(() => {
    if (S.target === 'global') api.invoke('profile:setGlobal', prof().global);
    else api.invoke('zone:set', { key: S.target, patch: prof().zones[S.target] });
  }, 25);

  function setParam(key, v) {
    const p = prof();
    let tgt;
    if (S.target === 'global') tgt = p.global;
    else { p.zones[S.target] = p.zones[S.target] || { source: 'custom', effect: p.global.effect, params: clone(p.global.params) }; tgt = p.zones[S.target]; }
    tgt.params = tgt.params || {};
    tgt.params[key] = v;
    commitParams();
    renderTargetsLight();
  }
  const renderTargetsLight = debounce(renderTargets, 120);

  function setZoneSource(src) {
    const p = prof();
    const zc = p.zones[S.target] || {};
    if (src === 'custom' && !zc.effect) { zc.effect = p.global.effect; zc.params = clone(p.global.params); }
    zc.source = src;
    p.zones[S.target] = zc;
    api.invoke('zone:set', { key: S.target, patch: zc });
    S.paramsSig = ''; renderParams(); renderTargets(); markGallery();
  }

  function resetParams() {
    const ti = targetInfo();
    if (ti.source !== 'custom') return;
    const params = FX.defaults(ti.effect);
    if (ti.kind === 'global') { prof().global.params = params; api.invoke('profile:setGlobal', prof().global); }
    else { prof().zones[S.target].params = params; api.invoke('zone:set', { key: S.target, patch: prof().zones[S.target] }); }
    renderParams(true);
  }

  function buildParam(pd, value, onChange) {
    const wrap = document.createElement('div');
    wrap.className = 'param';
    if (pd.type === 'range') {
      wrap.innerHTML = `<label class="pl">${esc(pd.label)}<span>${value}${pd.unit || ''}</span></label><input type="range" min="${pd.min}" max="${pd.max}" step="${pd.step || 1}" value="${value}">`;
      const inp = $('input', wrap), lab = $('span', wrap);
      inp.oninput = () => { lab.textContent = inp.value + (pd.unit || ''); onChange(+inp.value); };
    } else if (pd.type === 'toggle') {
      wrap.innerHTML = `<label class="switch"><input type="checkbox" ${value ? 'checked' : ''}><span></span><em>${esc(pd.label)}</em></label>`;
      $('input', wrap).onchange = e => onChange(e.target.checked);
    } else if (pd.type === 'select') {
      wrap.innerHTML = `<label class="pl">${esc(pd.label)}</label><select class="input">${pd.options.map(([v, l]) => `<option value="${v}" ${v === value ? 'selected' : ''}>${esc(l)}</option>`).join('')}</select>`;
      $('select', wrap).onchange = e => onChange(e.target.value);
    } else if (pd.type === 'color') {
      wrap.innerHTML = `<label class="pl">${esc(pd.label)}</label><div class="swatches"><div class="swatch" style="background:${value}"><input type="color" value="${value}"></div><input type="text" class="hexin" value="${value}"></div><div class="presets">${PRESETS.map(c => `<button style="background:${c}" data-c="${c}"></button>`).join('')}</div>`;
      const sw = $('.swatch', wrap), ci = $('input[type=color]', wrap), hx = $('.hexin', wrap);
      const set = v => { sw.style.background = v; ci.value = v; hx.value = v; onChange(v); };
      ci.oninput = () => set(ci.value);
      hx.onchange = () => { if (/^#?[0-9a-f]{6}$/i.test(hx.value.trim())) set('#' + hx.value.trim().replace('#', '').toLowerCase()); };
      $$('.presets button', wrap).forEach(b => b.onclick = () => set(b.dataset.c));
    } else if (pd.type === 'colors') {
      let cols = (Array.isArray(value) ? value : pd.default).slice();
      let selIdx = cols.length - 1;
      const draw = () => {
        wrap.innerHTML = `<label class="pl">${esc(pd.label)}<span>${cols.length}/${pd.max}</span></label><div class="swatches">${cols.map((c, i) => `<div class="swatch-wrap"><div class="swatch" data-i="${i}" style="background:${c};${i === selIdx ? 'outline:2px solid #fff;outline-offset:2px' : ''}"><input type="color" value="${c}"></div>${cols.length > pd.min ? `<span class="x" data-i="${i}">✕</span>` : ''}</div>`).join('')}${cols.length < pd.max ? '<button class="swatch add" title="Add color">+</button>' : ''}</div><div class="presets">${PRESETS.map(c => `<button style="background:${c}" data-c="${c}" title="Set selected color"></button>`).join('')}</div>`;
        $$('.swatch[data-i]', wrap).forEach(sw => {
          const i = +sw.dataset.i, ci = $('input', sw);
          ci.onclick = () => { selIdx = i; $$('.swatch[data-i]', wrap).forEach(s => s.style.outline = ''); sw.style.outline = '2px solid #fff'; sw.style.outlineOffset = '2px'; };
          ci.oninput = () => { cols[i] = ci.value; sw.style.background = ci.value; onChange(cols.slice()); };
        });
        $$('.x', wrap).forEach(x => x.onclick = e => { e.stopPropagation(); cols.splice(+x.dataset.i, 1); selIdx = Math.min(selIdx, cols.length - 1); onChange(cols.slice()); draw(); });
        const add = $('.add', wrap);
        if (add) add.onclick = () => { cols.push(FX.rgbToHex(FX.hsv(Math.random(), 1, 1))); selIdx = cols.length - 1; onChange(cols.slice()); draw(); };
        $$('.presets button', wrap).forEach(b => b.onclick = () => { cols[Math.max(0, selIdx)] = b.dataset.c; onChange(cols.slice()); draw(); });
      };
      draw();
    }
    return wrap;
  }

  // ---------------------------------------------------------------- devices view
  function renderDevices(force) {
    const sig = JSON.stringify(devices().map(d => [d.key, d.ledCount, d.zones.map(z => z.count)]).concat([S.st.activeProfile]));
    if (!force && sig === S.devicesSig) return;
    S.devicesSig = sig;
    const box = $('#deviceCards');
    if (!devices().length) { box.innerHTML = `<div class="empty">${S.st.status.connected ? 'No supported RGB devices were found.' : 'Scanning hardware…'}</div>`; return; }
    box.innerHTML = devices().map(d => deviceCardHtml(d)).join('');
    devices().forEach(d => bindDeviceCard(d));
    fillRanges(box);
  }

  function deviceCardHtml(d) {
    const cfg = devCfg(d);
    const hwModes = d.modes.filter(m => !/^direct$/i.test(m.name));
    const resizable = d.zones.filter(z => z.min !== z.max);
    return `<div class="dcard" data-key="${esc(d.key)}">
      <div class="dcard-head"><div class="dcard-icon">${TYPE_ICON[d.type] || '◆'}</div>
        <div style="flex:1;min-width:0"><h4>${esc(d.name)}</h4><small>${esc(d.vendor)} · ${esc(d.type)} · ${d.ledCount} LEDs · ${d.modes.length} modes</small></div>
        <button class="ghost small" data-act="identify" title="Flash this device white">Identify</button></div>
      <div class="dcard-body">
        <div class="kv"><label>Control</label><div class="seg" data-act="mode">
          <button data-m="software" class="${cfg.mode === 'software' ? 'on accent' : ''}" ${d.perLed ? '' : 'disabled title="No direct LED control on this device"'}>Software effects</button>
          ${hwModes.length ? `<button data-m="hardware" class="${cfg.mode === 'hardware' ? 'on accent' : ''}">Hardware mode</button>` : ''}
          <button data-m="untouched" class="${cfg.mode === 'untouched' ? 'on accent' : ''}">Don't control</button></div></div>
        ${cfg.mode === 'hardware' ? hwModeHtml(d, cfg) : ''}
        ${cfg.mode === 'software' ? `
        <div class="kv"><label>Brightness</label><div class="slider-row"><input type="range" min="0" max="100" value="${cfg.brightness}" data-act="bright"><span>${cfg.brightness}%</span></div></div>
        <div class="kv bal"><label>White balance</label><div style="display:flex;flex-direction:column;gap:8px">
          ${['r', 'g', 'b'].map((c, i) => `<div class="slider-row"><input class="${c}" type="range" min="0" max="100" value="${cfg.balance[i]}" data-act="bal" data-i="${i}"><span>${c.toUpperCase()} ${cfg.balance[i]}%</span></div>`).join('')}</div></div>
        <div class="kv"><label>Direction</label><label class="switch"><input type="checkbox" data-act="reverse" ${cfg.reverse ? 'checked' : ''}><span></span><em>Reverse LED order</em></label></div>
        <div class="kv"><label>Colour order</label><select class="input" data-act="order" style="width:120px">${['RGB', 'GRB', 'BRG', 'RBG', 'GBR', 'BGR'].map(o => `<option ${((S.st.settings.colorOrder || {})[d.key] || 'RGB') === o ? 'selected' : ''}>${o}</option>`).join('')}</select><small style="color:var(--text3);margin-left:10px">Change this if red shows as another colour</small></div>
        <div class="kv"><label>Update rate</label><select class="input" data-act="rate" style="width:120px">${[[0, 'Full'], [20, '20 fps'], [10, '10 fps'], [5, '5 fps'], [2, '2 fps']].map(([v, l]) => `<option value="${v}" ${+((S.st.settings.maxRate || {})[d.key] || 0) === v ? 'selected' : ''}>${l}</option>`).join('')}</select><small style="color:var(--text3);margin-left:10px">Lower uses less CPU; animations look less smooth</small></div>` : ''}
        <table class="zones-table"><tr><th>Zone</th><th>LEDs</th><th>Type</th></tr>
          ${d.zones.map(z => `<tr><td>${esc(z.name)}</td><td>${z.fixed
            ? `<input type="number" min="1" max="300" value="${z.count}" data-act="resize" data-fixed="1" data-zone="${esc(z.name)}"> <small style="color:var(--text3)">${z.virtual ? `custom · hardware has ${z.physical} <a href="#" data-act="zreset" data-zone="${esc(z.name)}">reset</a>` : 'hardware count'}</small>`
            : `<input type="number" min="${z.min}" max="${z.max}" value="${z.count}" data-act="resize" data-zone="${esc(z.name)}"> <small style="color:var(--text3)">max ${z.max}</small>`}</td><td>${['Single', 'Linear', 'Matrix'][z.type] || '—'}</td></tr>`).join('')}
        </table>
        <small style="color:var(--text3)">${resizable.length ? 'Addressable headers: set the LED count to match what is plugged in (fans, strips). ' : ''}You can give any zone a custom LED count so effects spread across it the way it looks on your desk. ${d.zones.some(z => z.fixed && z.physical === 1) ? 'Zones whose controller only takes one colour show the colour at their centre.' : 'Extra LEDs are mapped onto the real ones.'}</small>
        <div class="meta"><span><b>Location</b> ${esc(d.location.length > 70 ? d.location.slice(0, 70) + '…' : d.location)}</span>${d.version ? `<span><b>Firmware</b> ${esc(d.version)}</span>` : ''}${d.serial ? `<span><b>Serial</b> ${esc(d.serial)}</span>` : ''}</div>
      </div></div>`;
  }

  function hwModeHtml(d, cfg) {
    const hwModes = d.modes.filter(m => !/^direct$/i.test(m.name));
    const hw = cfg.hw || {};
    const m = hwModes.find(x => x.name === hw.mode) || hwModes[0];
    if (!m) return '';
    const speed = hw.speed ?? m.speed, bright = hw.brightness ?? m.brightness;
    const lo = Math.min(m.speedMin, m.speedMax), hi = Math.max(m.speedMin, m.speedMax);
    const colors = hw.colors && hw.colors.length ? hw.colors : m.colors;
    const dirs = DIRS.filter(([v]) => (+v <= 1 && m.flags & MODE_FLAGS.DIR_LR) || ((+v === 2 || +v === 3) && m.flags & MODE_FLAGS.DIR_UD) || (+v >= 4 && m.flags & MODE_FLAGS.DIR_HV));
    return `<div class="hw-box">
      <div class="kv"><label>Mode</label><select class="input" data-act="hwmode">${hwModes.map(x => `<option ${x.name === m.name ? 'selected' : ''}>${esc(x.name)}</option>`).join('')}</select></div>
      ${m.flags & MODE_FLAGS.SPEED && hi > lo ? `<div class="kv"><label>Speed</label><div class="slider-row"><input type="range" min="${lo}" max="${hi}" value="${speed}" data-act="hwspeed" ${m.speedMin > m.speedMax ? 'style="direction:rtl"' : ''}><span></span></div></div>` : ''}
      ${m.flags & MODE_FLAGS.BRIGHTNESS && m.brightnessMax > m.brightnessMin ? `<div class="kv"><label>Brightness</label><div class="slider-row"><input type="range" min="${m.brightnessMin}" max="${m.brightnessMax}" value="${bright}" data-act="hwbright"><span></span></div></div>` : ''}
      ${dirs.length ? `<div class="kv"><label>Direction</label><select class="input" data-act="hwdir">${dirs.map(([v, l]) => `<option value="${v}" ${+v === (hw.direction ?? m.direction) ? 'selected' : ''}>${l}</option>`).join('')}</select></div>` : ''}
      ${m.colorMode === 2 && m.colorsMax > 0 ? `<div class="kv"><label>Colors</label><div class="swatches">${colors.slice(0, m.colorsMax).map((c, i) => `<div class="swatch" style="background:${c}"><input type="color" value="${c}" data-act="hwcolor" data-i="${i}"></div>`).join('')}</div></div>` : ''}
      <small style="color:var(--text3)">Hardware modes run on the device's own controller, so they keep going even when this app is closed.</small>
    </div>`;
  }

  function bindDeviceCard(d) {
    const card = $(`.dcard[data-key="${CSS.escape(d.key)}"]`); if (!card) return;
    const patch = (p, rerender) => { prof().devices[d.key] = Object.assign({}, devCfg(d), prof().devices[d.key], p); api.invoke('device:set', { key: d.key, patch: p }); if (rerender) renderDevices(true); S.stageSig = ''; };
    const patchD = debounce(patch, 60);
    $('[data-act=identify]', card).onclick = () => { api.invoke('device:identify', d.key); toast(`Flashing ${d.name}`); };
    $$('[data-act=mode] button', card).forEach(b => b.onclick = () => { if (!b.disabled) patch({ mode: b.dataset.m }, true); });
    const br = $('[data-act=bright]', card);
    if (br) br.oninput = () => { br.nextElementSibling.textContent = br.value + '%'; patchD({ brightness: +br.value }); };
    $$('[data-act=bal]', card).forEach(s => s.oninput = () => {
      const bal = devCfg(d).balance.slice(); bal[+s.dataset.i] = +s.value;
      s.nextElementSibling.textContent = `${'RGB'[+s.dataset.i]} ${s.value}%`;
      prof().devices[d.key] = Object.assign({}, prof().devices[d.key], { balance: bal });
      patchD({ balance: bal });
    });
    const rv = $('[data-act=reverse]', card); if (rv) rv.onchange = () => patch({ reverse: rv.checked });
    const rt = $('[data-act=rate]', card); if (rt) rt.onchange = () => { const m = Object.assign({}, S.st.settings.maxRate); if (+rt.value) m[d.key] = +rt.value; else delete m[d.key]; S.st.settings.maxRate = m; api.invoke('settings:set', { maxRate: m }); };
    const od = $('[data-act=order]', card); if (od) od.onchange = () => api.invoke('settings:set', { colorOrder: Object.assign({}, S.st.settings.colorOrder, { [d.key]: od.value }) });
    $$('[data-act=resize]', card).forEach(inp => inp.onchange = async () => {
      const v = Math.max(+inp.min, Math.min(+inp.max, Math.round(+inp.value || 0)));
      inp.value = v;
      await api.invoke('zone:resize', { deviceKey: d.key, zone: inp.dataset.zone, count: v });
      toast(`${inp.dataset.zone}: ${v} LEDs`);
    });
    $$('[data-act=zreset]', card).forEach(l => l.onclick = async ev => { ev.preventDefault(); await api.invoke('zone:resize', { deviceKey: d.key, zone: l.dataset.zone, count: null }); toast(`${l.dataset.zone}: back to the hardware LED count`); });
    // hardware mode controls
    const hw = () => Object.assign({}, devCfg(d).hw);
    const mSel = $('[data-act=hwmode]', card);
    if (mSel) {
      mSel.onchange = () => {
        const m = d.modes.find(x => x.name === mSel.value);
        patch({ hw: { mode: m.name, speed: m.speed, brightness: m.brightness, direction: m.direction, colors: m.colors } }, true);
      };
      const lab = (inp, fmt) => { const s = inp.nextElementSibling; const f = () => { s.textContent = fmt(inp); }; f(); return f; };
      const sp = $('[data-act=hwspeed]', card);
      if (sp) { const f = lab(sp, i => Math.round(((+i.value - +i.min) / ((+i.max - +i.min) || 1)) * 100) + '%'); sp.oninput = () => { f(); patchD({ hw: Object.assign(hw(), { mode: mSel.value, speed: +sp.value }) }); }; }
      const bb = $('[data-act=hwbright]', card);
      if (bb) { const f = lab(bb, i => Math.round(((+i.value - +i.min) / ((+i.max - +i.min) || 1)) * 100) + '%'); bb.oninput = () => { f(); patchD({ hw: Object.assign(hw(), { mode: mSel.value, brightness: +bb.value }) }); }; }
      const dr = $('[data-act=hwdir]', card); if (dr) dr.onchange = () => patch({ hw: Object.assign(hw(), { mode: mSel.value, direction: +dr.value }) });
      $$('[data-act=hwcolor]', card).forEach(ci => ci.oninput = () => {
        const m = d.modes.find(x => x.name === mSel.value);
        const cols = (hw().colors && hw().colors.length ? hw().colors : m.colors).slice();
        cols[+ci.dataset.i] = ci.value; ci.parentElement.style.background = ci.value;
        patchD({ hw: Object.assign(hw(), { mode: mSel.value, colors: cols }) });
      });
    }
  }

  // ---------------------------------------------------------------- profiles view
  function renderProfiles() {
    const st = S.st;
    $('#profileCards').innerHTML = st.profiles.map((n, i) => {
      const active = n === st.activeProfile;
      return `<div class="pcard ${active ? 'active' : ''}" data-n="${esc(n)}"><canvas></canvas>
        <div class="pc-body"><div class="pc-name">${esc(n)} ${active ? '<span class="active-tag">ACTIVE</span>' : ''}${i < 9 ? `<span class="key"><kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>${i + 1}</kbd></span>` : ''}</div>
        <div class="pc-sub" data-sub></div></div>
        <div class="pc-actions">${active ? '' : '<button class="primary small" data-a="activate">Activate</button>'}<span class="grow"></span>
          <button class="icon-btn" data-a="up" title="Move up">↑</button><button class="icon-btn" data-a="down" title="Move down">↓</button>
          <button class="icon-btn" data-a="rename" title="Rename">✎</button><button class="icon-btn" data-a="dup" title="Duplicate">⧉</button>
          <button class="icon-btn" data-a="export" title="Export to file">⇩</button><button class="icon-btn" data-a="delete" title="Delete">🗑</button></div></div>`;
    }).join('');
    S.profileTiles = [];
    $$('#profileCards .pcard').forEach(card => {
      const n = card.dataset.n;
      $$('[data-a]', card).forEach(b => b.onclick = () => profileAction(b.dataset.a, n));
      card.ondblclick = () => api.invoke('profiles:activate', n);
    });
    // previews use the stored global effect of each profile
    window.__profilesCache = window.__profilesCache || {};
    st.profiles.forEach(n => {
      const card = $(`.pcard[data-n="${CSS.escape(n)}"]`);
      const pr = n === st.activeProfile ? prof() : (st.summaries || {})[n];
      if (pr) addProfileTile(card, pr);
    });
  }
  function addProfileTile(card, pr) {
    const g = pr.global;
    const ndev = Object.values(pr.devices || {}).filter(x => x.mode === 'hardware').length;
    $('[data-sub]', card).textContent = `${FX.byId[g.effect]?.name || g.effect} · ${pr.brightness ?? 100}% brightness${pr.span ? ' · spanning' : ''}${ndev ? ` · ${ndev} HW mode` : ''}`;
    S.profileTiles.push({ cv: $('canvas', card), inst: FX.instance(g.effect, 48), p: FX.resolve(g.effect, g.params), bright: (pr.brightness ?? 100) / 100 });
  }

  async function profileAction(a, n) {
    if (a === 'activate') return api.invoke('profiles:activate', n);
    if (a === 'up' || a === 'down') return api.invoke('profiles:move', { name: n, dir: a === 'up' ? -1 : 1 });
    if (a === 'rename') { const v = await prompt('Rename profile', n); if (v && v !== n) { const ok = await api.invoke('profiles:rename', { from: n, to: v }); if (!ok) toast('That name is taken', 'error'); } return; }
    if (a === 'dup') { const v = await prompt('Duplicate profile', n + ' copy', 'Create'); if (v) await api.invoke('profiles:create', { name: v, copyFrom: n }); return; }
    if (a === 'export') { if (await api.invoke('profiles:export', n)) toast('Profile exported'); return; }
    if (a === 'delete') {
      if (S.st.profiles.length <= 1) return toast('You need at least one profile', 'error');
      if (await confirmBox('Delete profile', `Delete “${n}”? This cannot be undone.`)) await api.invoke('profiles:delete', n);
    }
  }
  async function newProfile() {
    const v = await prompt('New profile', 'My profile', 'Create');
    if (v) { await api.invoke('profiles:create', { name: v, copyFrom: S.st.activeProfile }); toast(`Created “${v}” from the current profile`); }
  }

  // ---------------------------------------------------------------- hardware view
  async function scanHardware(force) {
    if (S.hw && !force) return renderHardware();
    $('#hwList').innerHTML = '<div class="empty">Scanning hardware… this takes a few seconds.</div>';
    S.hw = await api.invoke('hardware:scan');
    renderHardware();
  }
  function renderHardware() {
    const hw = S.hw; if (!hw) return;
    if (hw.error) { $('#hwList').innerHTML = `<div class="empty">Scan failed: ${esc(hw.error)}</div>`; return; }
    $('#conflictBox').innerHTML = hw.conflicts?.length ? `<div class="conflicts"><b>Other RGB software is running:</b> ${hw.conflicts.map(esc).join(', ')}.<br>These apps can fight with SiR RGB Commander over the same devices (flicker, colors snapping back). For best results, disable their lighting control or quit them.</div>` : '';
    const labels = { controlled: 'Controlled', unsupported: 'RGB, no software control', unknown: 'Not detected', none: 'No RGB' };
    const groups = {};
    hw.items.forEach(it => (groups[it.category] = groups[it.category] || []).push(it));
    const order = ['Motherboard', 'CPU', 'Graphics', 'Memory', 'Sound card', 'Power supply', 'USB device', 'Storage', 'Audio'];
    const cats = Object.keys(groups).sort((a, b) => (order.indexOf(a) + 99) % 99 - (order.indexOf(b) + 99) % 99);
    const total = hw.items.length, ctl = hw.items.filter(i => i.rgb === 'controlled').length;
    $('#hwList').innerHTML = `<p>${esc(hw.os || '')} · ${total} components · <b style="color:var(--ok)">${ctl} with controllable RGB</b></p>` + cats.map(c => `<div class="hw-group"><h3>${esc(c)}</h3>${groups[c].map(it => `
      <div class="hw-item"><div><b>${esc(it.name)}</b><br><small>${esc(it.detail)}</small></div><div><span class="badge ${it.rgb}">${labels[it.rgb] || it.rgb}</span></div>${it.note ? `<div class="hw-note">${esc(it.note)}</div>` : ''}</div>`).join('')}</div>`).join('');
  }

  // ---------------------------------------------------------------- settings view
  async function renderSettings() {
    const s = S.st.settings;
    const sw = (key, title, sub) => `<div class="srow"><div><b>${title}</b><small>${sub}</small></div><div class="ctl"><label class="switch"><input type="checkbox" data-s="${key}" ${s[key] ? 'checked' : ''}><span></span></label></div></div>`;
    $('#settingsGrid').innerHTML = `
      <div class="sgroup"><h3>Hardware</h3>
        <div class="srow"><div><b>Status</b><small>${S.st.status.connected ? `${devices().length} devices under control` : esc(S.st.status.error || 'Scanning…')}</small></div><div class="ctl"><button class="ghost small" id="sReconnect">Rescan devices</button></div></div>
        <div class="srow"><div><b>Built-in drivers</b><small>${esc((S.st.status.drivers || []).join(' · '))}</small></div></div>
        ${sw('autoReconnect', 'Reconnect automatically', 'Rescan when a supported device is plugged in or removed, and after the PC wakes from sleep')}
        ${(S.st.status.errors || []).length ? `<div class="note" style="margin:0">${S.st.status.errors.map(esc).join('<br>')}</div>` : ''}
      </div>
      <div class="sgroup"><h3>Performance</h3>
        <div class="srow"><div><b>Frame rate</b><small>Higher is smoother; lower uses less CPU and bus time</small></div><div class="ctl"><select class="input" data-s="fps" style="width:120px">${[15, 20, 30, 45, 60].map(f => `<option value="${f}" ${+s.fps === f ? 'selected' : ''}>${f} fps</option>`).join('')}</select></div></div>
        <div class="srow"><div><b>Gaming mode</b><small>Lower the frame rate while a fullscreen game or video is in front</small></div><div class="ctl"><select class="input" data-s="gamingFps" style="width:120px">${[[0, 'Off'], [20, '20 fps'], [15, '15 fps'], [10, '10 fps'], [5, '5 fps']].map(([v, l]) => `<option value="${v}" ${+(s.gamingFps || 0) === v ? 'selected' : ''}>${l}</option>`).join('')}</select></div></div>
        <div class="srow"><div><b>Accent color</b><small>Interface highlight color</small></div><div class="ctl"><div class="swatch" style="background:${s.accent};width:30px;height:30px"><input type="color" data-s="accent" value="${s.accent}"></div></div></div>
      </div>
      <div class="sgroup"><h3>Startup &amp; window</h3>
        ${sw('launchAtLogin', 'Launch at Windows sign-in', 'Apply your lighting automatically when you log in')}
        ${sw('startMinimized', 'Start minimized to tray', 'Run quietly in the notification area')}
        ${sw('closeToTray', 'Close button keeps running in tray', 'Effects keep playing when the window is closed')}
        ${sw('minimizeToTray', 'Minimize to tray', 'The minimize button hides the window to the tray icon instead of the taskbar')}
        ${sw('offWhenAway', 'Lights off when away', 'Turn the lights off while the PC is locked, the display is off or the PC sleeps, and back on when you return')}
        <div class="srow"><div><b>When the app quits</b><small>What your devices should do after exit</small></div><div class="ctl"><select class="input" data-s="onExit" style="width:190px">
          <option value="keep" ${s.onExit === 'keep' ? 'selected' : ''}>Keep last colors</option><option value="hardware" ${s.onExit === 'hardware' ? 'selected' : ''}>Switch to hardware rainbow</option><option value="off" ${s.onExit === 'off' ? 'selected' : ''}>Turn lights off</option></select></div></div>
      </div>
      <div class="sgroup"><h3>Hotkeys</h3>
        ${sw('hotkeys', 'Global hotkeys', 'Work from any app, even when this window is hidden')}
        <div class="hotkeys" id="keybinds"></div>
        <small class="muted" style="display:block;margin-top:10px">Click a shortcut, then press the new keys. Esc cancels, Backspace removes the shortcut.</small>
      </div>
      <div class="sgroup"><h3>Automation</h3>
        <div class="srow"><div><b>Game &amp; app profiles</b><small>Switch to a profile while an app is running, and back when it closes</small></div></div>
        <div id="appRules" class="app-rules"></div>
        <div class="row app-add"><input type="text" class="input" id="arExe" list="arApps" placeholder="game.exe" spellcheck="false"><datalist id="arApps"></datalist><select class="input" id="arProf">${S.st.profiles.map(n => `<option ${n === S.st.activeProfile ? 'selected' : ''}>${esc(n)}</option>`).join('')}</select><button class="ghost small" id="arAdd">Add</button></div>
        ${sw('scheduleOn', 'Schedule', 'Change the lighting every day between two times')}
        <div class="srow"><div><b>Between</b><small>Times past midnight work too, e.g. 23:00 to 07:00</small></div><div class="ctl row"><input type="time" class="input" data-s="scheduleFrom" value="${esc(s.scheduleFrom || '23:00')}"><span class="muted">and</span><input type="time" class="input" data-s="scheduleTo" value="${esc(s.scheduleTo || '07:00')}"></div></div>
        <div class="srow"><div><b>During that time</b><small>A game profile still takes over while its game runs</small></div><div class="ctl row"><select class="input" data-s="scheduleAction" style="width:150px">${[['dim', 'Dim to'], ['off', 'Lights off'], ['profile', 'Use profile']].map(([v, l]) => `<option value="${v}" ${(s.scheduleAction || 'dim') === v ? 'selected' : ''}>${l}</option>`).join('')}</select>
          ${(s.scheduleAction || 'dim') === 'dim' ? `<select class="input" data-s="scheduleBrightness" style="width:90px">${[5, 10, 20, 30, 50, 70].map(v => `<option value="${v}" ${+(s.scheduleBrightness ?? 20) === v ? 'selected' : ''}>${v}%</option>`).join('')}</select>` : ''}
          ${s.scheduleAction === 'profile' ? `<select class="input" data-s="scheduleProfile" style="width:150px">${S.st.profiles.map(n => `<option ${n === s.scheduleProfile ? 'selected' : ''}>${esc(n)}</option>`).join('')}</select>` : ''}</div></div>
      </div>
      <div class="sgroup"><h3>Updates</h3>
        ${sw('checkUpdates', 'Check for updates at startup', 'Looks for a newer release on GitHub a few seconds after the app starts')}
        <div class="srow"><div><b>Version ${esc(S.st.version || '')}</b><small id="updMsg">${updText()}</small><div class="upd-bar hidden" id="updBar"><span id="updFill"></span></div></div>
          <div class="ctl row"><button class="ghost small" id="updCheck">Check for updates</button><button class="small hidden" id="updInstall">Download &amp; install</button></div></div>
      </div>
      <div class="sgroup"><h3>About</h3>
        <p>SiR RGB Commander ${esc(S.st.version || '')} · alpha. All hardware is driven by built-in drivers (USB HID, AMD display I2C and the Creative audio driver). No other RGB software is needed; profiles and settings are stored locally.</p>
        <div class="row"><button class="ghost small" id="sFolder">Open settings folder</button><button class="ghost small" id="sRelease">Release notes</button></div>
      </div>`;
    const g = $('#settingsGrid');
    $$('[data-s]', g).forEach(el => {
      const key = el.dataset.s;
      const ev = el.type === 'checkbox' || el.tagName === 'SELECT' ? 'change' : el.type === 'color' ? 'input' : 'change';
      el.addEventListener(ev, () => {
        let v = el.type === 'checkbox' ? el.checked : el.value;
        if (key === 'port' || key === 'fps' || key === 'gamingFps' || key === 'scheduleBrightness') v = +v;
        if (key === 'accent') el.parentElement.style.background = v;
        api.invoke('settings:set', { [key]: v });
        if (key === 'scheduleAction') { s.scheduleAction = v; renderSettings(); }
      });
    });
    renderAppRules();
    $('#arAdd').onclick = () => {
      const exe = $('#arExe').value.trim(); if (!exe) return toast('Type the app\'s exe name, e.g. game.exe', 'error');
      const rules = (S.st.settings.appProfiles || []).filter(x => x.exe.toLowerCase() !== exe.toLowerCase()).concat([{ exe, profile: $('#arProf').value }]);
      S.st.settings.appProfiles = rules; api.invoke('settings:set', { appProfiles: rules }); $('#arExe').value = ''; renderAppRules();
    };
    api.invoke('apps:running').then(list => { const dl = $('#arApps'); if (dl) dl.innerHTML = list.map(n => `<option value="${esc(n)}">`).join(''); }).catch(() => {});
    renderKeybinds();
    $('#sReconnect').onclick = () => api.invoke('devices:rescan');
    $('#sFolder').onclick = () => api.invoke('config:folder');
    $('#sRelease').onclick = () => api.invoke('update:open');
    $('#updCheck').onclick = checkUpdates;
    $('#updInstall').onclick = installUpdate;
    showUpdate();
  }

  function renderAppRules() {
    const box = $('#appRules'); if (!box) return;
    const rules = S.st.settings.appProfiles || [];
    box.innerHTML = rules.length ? rules.map((x, i) => `<div class="app-rule"><b>${esc(x.exe)}</b><span class="muted">→</span><span>${esc(x.profile)}${S.st.profiles.includes(x.profile) ? '' : ' <em class="muted">(profile missing)</em>'}</span><button class="ghost small" data-rm="${i}" title="Remove">✕</button></div>`).join('') : '<small class="muted">No app profiles yet. Pick a running app or type its exe name, choose a profile, then press Add.</small>';
    $$('[data-rm]', box).forEach(b => b.onclick = () => {
      const rules2 = rules.filter((_, i) => i !== +b.dataset.rm);
      S.st.settings.appProfiles = rules2; api.invoke('settings:set', { appProfiles: rules2 }); renderAppRules();
    });
  }

  // ---------------------------------------------------------------- updates
  function updText() {
    const u = S.update;
    if (!u) return 'Not checked yet';
    if (u.busy) return u.busy;
    if (u.ok === false) return u.error || 'Update check failed';
    return u.updateAvailable ? `Version ${u.latestVersion} is available${u.prerelease ? ' (pre-release)' : ''}` : `You have the latest version (${u.latestVersion})`;
  }
  function showUpdate() {
    const m = $('#updMsg'); if (!m) return;
    m.textContent = updText();
    $('#updInstall').classList.toggle('hidden', !(S.update && S.update.updateAvailable && !S.update.busy));
    $('#updCheck').disabled = !!(S.update && S.update.busy);
  }
  async function checkUpdates() {
    S.update = { busy: 'Checking…' }; showUpdate();
    try { S.update = await api.invoke('update:check'); } catch (e) { S.update = { ok: false, error: String(e) }; }
    showUpdate();
  }
  async function installUpdate() {
    const u = S.update; if (!u || !u.updateAvailable) return;
    S.update = Object.assign({}, u, { busy: `Downloading ${u.latestVersion}…` }); showUpdate();
    $('#updBar').classList.remove('hidden');
    try { await api.invoke('update:install'); S.update.busy = 'Starting the installer…'; }
    catch (e) { S.update = Object.assign({}, u, { busy: null, ok: false, error: String(e) }); $('#updBar').classList.add('hidden'); }
    showUpdate();
  }
  async function exportDevices() {
    const b = $('#exportHw'); b.disabled = true; const t = b.textContent; b.textContent = 'Collecting…';
    try { const p = await api.invoke('devices:export'); if (p) toast(`Device list saved to ${p}`); }
    catch (e) { toast('Export failed: ' + e, 'error'); }
    b.disabled = false; b.textContent = t;
  }
  async function reportDevice() {
    toast('Save the device list first, then attach it to the issue that opens');
    let p = null;
    try { p = await api.invoke('devices:export'); } catch (e) { return toast('Export failed: ' + e, 'error'); }
    if (!p) return;
    api.invoke('devices:report');
    toast(`Attach ${p} to the GitHub issue`);
  }
  if (api.onUpdate) api.onUpdate(p => {
    const f = $('#updFill'); if (!f || !p.total) return;
    f.style.width = Math.round(p.done / p.total * 100) + '%';
    const m = $('#updMsg'); if (m && S.update && S.update.busy) m.textContent = `${S.update.busy} ${(p.done / 1048576).toFixed(1)} / ${(p.total / 1048576).toFixed(1)} MB`;
  });

  // ---------------------------------------------------------------- audio source picker
  async function renderAudioPicker() {
    const box = $('#audioSrc'); if (!box) return;
    if (!S.audioDevices || Date.now() - (S.audioDevicesT || 0) > 15000) { S.audioDevices = await api.invoke('audio:devices'); S.audioDevicesT = Date.now(); }
    const d = S.audioDevices || {}, cur = S.st.settings.audioDevice || 'default-output', gain = S.st.settings.audioGain ?? 100;
    const opt = (v, label) => `<option value="${esc(v)}" ${v === cur ? 'selected' : ''}>${esc(label)}</option>`;
    const defOut = (d.outputs || []).find(o => o.id === d.defaultOutput);
    box.innerHTML = `<label class="lbl">Listen to</label>
      <select class="input" id="audioDev" style="width:100%">
        ${opt('default-output', 'Default playback device' + (defOut ? ` (${defOut.name})` : ''))}
        <optgroup label="Playback devices (what they play)">${(d.outputs || []).map(o => opt('out:' + o.id, o.name)).join('')}</optgroup>
        <optgroup label="Recording devices (mic / line-in)">${(d.inputs || []).map(o => opt('in:' + o.id, o.name)).join('')}</optgroup>
      </select>
      <label class="lbl" style="margin-top:10px">Sensitivity <span id="gainVal">${gain}%</span></label>
      <input type="range" id="audioGain" min="25" max="400" step="5" value="${gain}">
      <div class="meter"><i id="audioMeter"></i></div>
      <small class="muted">${S.audio && S.audio.error ? 'Could not open this device: ' + esc(S.audio.error) : 'Audio is analysed live and never recorded or saved.'}</small>`;
    $('#audioDev').onchange = e => api.invoke('settings:set', { audioDevice: e.target.value });
    const g = $('#audioGain'); fillRange && fillRange(g);
    g.oninput = () => { $('#gainVal').textContent = g.value + '%'; fillRange && fillRange(g); };
    g.onchange = () => api.invoke('settings:set', { audioGain: +g.value });
  }

  // ---------------------------------------------------------------- hotkey editor
  const KB_ACTIONS = [
    ['power', 'Lights on / off'], ['brightUp', 'Brightness +10%'], ['brightDown', 'Brightness −10%'],
    ['nextProfile', 'Next profile'], ['prevProfile', 'Previous profile'], ['profileDigits', 'Jump to profile 1–9 (modifiers + number)'],
  ];
  const KEY_NAMES = { ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right', ' ': 'Space', '+': 'Plus' };
  const KEY_GLYPH = { CommandOrControl: 'Ctrl', Up: '↑', Down: '↓', Left: '←', Right: '→', Super: 'Win' };
  function accToHtml(acc, digits) {
    if (!acc) return '<span class="muted">Not set</span>';
    const parts = acc.split('+').map(p => `<kbd>${esc(KEY_GLYPH[p] || p)}</kbd>`);
    if (digits) parts.push('<kbd>1</kbd>…<kbd>9</kbd>');
    return parts.join('+');
  }
  function eventToAcc(e, modifiersOnly) {
    const mods = [];
    if (e.ctrlKey) mods.push('CommandOrControl');
    if (e.altKey) mods.push('Alt');
    if (e.shiftKey) mods.push('Shift');
    if (e.metaKey) mods.push('Super');
    if (modifiersOnly) return mods.length ? mods.join('+') : null;
    if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return null;
    const key = KEY_NAMES[e.key] || (e.code.startsWith('Key') ? e.code.slice(3) : e.code.startsWith('Digit') ? e.code.slice(5)
      : e.code.startsWith('Numpad') ? 'num' + e.code.slice(6).toLowerCase() : /^F\d+$/.test(e.key) ? e.key : e.key.length === 1 ? e.key.toUpperCase() : e.key);
    if (!mods.length && !/^F\d+$/.test(key)) return null; // a bare letter would block typing in every app
    return [...mods, key].join('+');
  }
  function renderKeybinds() {
    const box = $('#keybinds'); if (!box) return;
    const kb = S.st.keybinds || {}, failed = S.st.hotkeyFailures || [];
    box.innerHTML = KB_ACTIONS.map(([id, label]) => `<button class="kb" data-kb="${id}" title="Click to change">${accToHtml(kb[id], id === 'profileDigits')}</button><span>${label}${failed.includes(id) ? ' <b style="color:#f5a524">· already used by another app</b>' : ''}</span>`).join('') +
      '<span></span><span><button class="ghost small" id="kbReset">Restore defaults</button></span>';
    $$('[data-kb]', box).forEach(btn => { btn.onclick = () => captureKey(btn, btn.dataset.kb); });
    $('#kbReset').onclick = () => api.invoke('settings:set', { keybinds: {} }).then(() => setTimeout(renderSettings, 50));
  }
  function captureKey(btn, id) {
    const digits = id === 'profileDigits';
    btn.classList.add('capturing'); btn.textContent = digits ? 'Hold modifiers (e.g. Ctrl+Alt)…' : 'Press keys…';
    api.invoke('hotkeys:suspend', true); // so pressing an existing shortcut reaches this window
    let lastMods = null;
    const finish = async acc => {
      window.removeEventListener('keydown', onKey, true); window.removeEventListener('keyup', onUp, true);
      if (acc !== undefined) {
        const kb = Object.assign({}, S.st.keybinds, { [id]: acc });
        if (acc) for (const k of Object.keys(kb)) if (k !== id && kb[k] === acc) kb[k] = ''; // one shortcut, one action
        await api.invoke('settings:set', { keybinds: kb });
      }
      await api.invoke('hotkeys:suspend', false);
      setTimeout(renderSettings, 50);
    };
    const onKey = e => {
      e.preventDefault(); e.stopPropagation();
      if (e.key === 'Escape') return finish();
      if (e.key === 'Backspace' || e.key === 'Delete') return finish('');
      if (digits) { lastMods = eventToAcc(e, true); btn.innerHTML = lastMods ? accToHtml(lastMods, true) : 'Hold modifiers…'; return; }
      const acc = eventToAcc(e);
      if (acc) finish(acc); else { const mods = eventToAcc(e, true); btn.innerHTML = mods ? accToHtml(mods) + '+…' : 'Press keys…'; }
    };
    const onUp = e => { if (digits && lastMods && !(e.ctrlKey || e.altKey || e.shiftKey || e.metaKey)) finish(lastMods); };
    window.addEventListener('keydown', onKey, true); window.addEventListener('keyup', onUp, true);
  }

  // ---------------------------------------------------------------- animation loop
  let loopOn = false, lastDraw = 0;
  function startLoop() { if (!loopOn && S.visible !== false && !document.hidden) { loopOn = true; requestAnimationFrame(loop); } }
  function loop(now) {
    if (S.visible === false || document.hidden) { loopOn = false; return; }
    // previews only need ~30 fps; skipping alternate frames halves the UI's CPU use
    if (now - lastDraw < 30) { requestAnimationFrame(loop); return; }
    lastDraw = now;
    const t = performance.now() / 1000;
    if (S.view === 'lighting') {
      drawStage();
      const ctx = { t, dt: 1 / 60, audio: fakeAudio(t), cpu: 0.5 + 0.4 * Math.sin(t * 0.7), screen: fakeScreen(t) };
      const ti = S.st ? targetInfo() : null;
      for (const tile of S.galleryTiles) {
        const p = ti && ti.source === 'custom' && ti.effect === tile.id ? FX.resolve(tile.id, ti.params) : tile.p;
        drawStrip(tile.cv, tile.inst.render(ctx, p));
      }
    } else if (S.view === 'profiles') {
      const ctx = { t, dt: 1 / 60, audio: fakeAudio(t), cpu: 0.5, screen: fakeScreen(t) };
      for (const tile of S.profileTiles) drawStrip(tile.cv, tile.inst.render(ctx, tile.p).map(c => [c[0] * tile.bright, c[1] * tile.bright, c[2] * tile.bright]));
    }
    requestAnimationFrame(loop);
  }

  // ---------------------------------------------------------------- state
  function onState(st) {
    const prevProfile = S.st && S.st.activeProfile;
    S.st = st;
    if (prevProfile && prevProfile !== st.activeProfile) { S.paramsSig = ''; S.devicesSig = ''; }
    window.__profilesCache = window.__profilesCache || {};
    window.__profilesCache[st.activeProfile] = st.profile;
    renderHeader();
    renderStage();
    renderTargets();
    renderParams();
    markGallery();
    if (S.view === 'devices') renderDevices();
    if (S.view === 'profiles') renderProfiles();
  }

  async function init() {
    bindChrome();
    S.st = await api.invoke('state:get');
    renderGallery();
    api.onState(onState);
    api.onStatus(s => { const was = S.st?.status?.connected; renderStatus(s); if (S.st && was !== s.connected) { S.stageSig = ''; renderStage(); } });
    api.onFrame(f => { S.frame = f; });
    api.onToast(t => toast(t.text, t.kind));
    const showAudio = s => { S.audio = s || {}; $('#sbAudio').classList.toggle('hidden', !S.audio.active); $('#sbAudio').textContent = S.audio.active ? `● Listening: ${S.audio.device?.name || 'audio'}` : ''; };
    api.onAudioState(s => { showAudio(s); if ($('#audioSrc')) renderAudioPicker(); });
    api.onAudioLevel(l => { const m = $('#audioMeter'); if (m) m.style.width = Math.round(Math.min(1, l) * 100) + '%'; });
    showAudio(S.st && S.st.audio);
    onState(await api.invoke('state:get'));
    if (api.onVisible) api.onVisible(v => { S.visible = v; if (v) startLoop(); });
    document.addEventListener('visibilitychange', startLoop);
    startLoop();
    // conflicts warning once at start
    const c = await api.invoke('conflicts');
    if (c.length) toast(`Other RGB apps running: ${c.join(', ')} — they may override colors`, 'error');
  }

  init();
})();
