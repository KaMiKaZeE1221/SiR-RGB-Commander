// Effect library shared by the engine (main process) and the UI previews (renderer).
// Each effect: { id, name, category, icon, params:[...], create(n) -> state, render(state, ctx, out) }
// out is an array of n [r,g,b] arrays (0..255 floats). ctx = { t, dt, p, audio, cpu, screen, u:Float32Array }
(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.SiREffects = factory();
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';

  // ---------- helpers ----------
  const clamp = (v, a = 0, b = 1) => (v < a ? a : v > b ? b : v);
  const fract = x => x - Math.floor(x);
  const lerp = (a, b, t) => a + (b - a) * t;
  const smooth = t => t * t * (3 - 2 * t);

  function hsv(h, s, v) {
    h = fract(h) * 6;
    const i = Math.floor(h), f = h - i, p = v * (1 - s), q = v * (1 - f * s), t = v * (1 - (1 - f) * s);
    let r, g, b;
    switch (i) {
      case 0: r = v; g = t; b = p; break;
      case 1: r = q; g = v; b = p; break;
      case 2: r = p; g = v; b = t; break;
      case 3: r = p; g = q; b = v; break;
      case 4: r = t; g = p; b = v; break;
      default: r = v; g = p; b = q;
    }
    return [r * 255, g * 255, b * 255];
  }

  function hexToRgb(h) {
    if (Array.isArray(h)) return h;
    h = String(h || '#000000').replace('#', '');
    if (h.length === 3) h = h.split('').map(c => c + c).join('');
    const n = parseInt(h, 16) || 0;
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  const rgbToHex = c => '#' + c.map(v => Math.round(clamp(v, 0, 255)).toString(16).padStart(2, '0')).join('');

  const mix = (a, b, t) => [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];
  const scale = (c, k) => [c[0] * k, c[1] * k, c[2] * k];

  // Sample a list of colors as a gradient. wrap=true makes it loop seamlessly.
  function gradient(cols, t, wrap) {
    const n = cols.length;
    if (n === 0) return [0, 0, 0];
    if (n === 1) return cols[0];
    if (wrap) {
      t = fract(t) * n;
      const i = Math.floor(t);
      return mix(cols[i % n], cols[(i + 1) % n], smooth(t - i));
    }
    t = clamp(t) * (n - 1);
    const i = Math.min(n - 2, Math.floor(t));
    return mix(cols[i], cols[i + 1], t - i);
  }

  // Smooth value noise (1D / 2D)
  const PERM = new Uint8Array(512);
  (function () {
    let s = 1337;
    const p = Array.from({ length: 256 }, (_, i) => i);
    for (let i = 255; i > 0; i--) { s = (s * 16807) % 2147483647; const j = s % (i + 1); [p[i], p[j]] = [p[j], p[i]]; }
    for (let i = 0; i < 512; i++) PERM[i] = p[i & 255];
  })();
  const hash2 = (x, y) => PERM[(PERM[x & 255] + y) & 511] / 255;
  function noise2(x, y) {
    const xi = Math.floor(x), yi = Math.floor(y), xf = smooth(x - xi), yf = smooth(y - yi);
    const a = hash2(xi, yi), b = hash2(xi + 1, yi), c = hash2(xi, yi + 1), d = hash2(xi + 1, yi + 1);
    return lerp(lerp(a, b, xf), lerp(c, d, xf), yf);
  }
  const fbm = (x, y) => noise2(x, y) * 0.6 + noise2(x * 2.03, y * 2.1) * 0.3 + noise2(x * 4.1, y * 3.9) * 0.1;

  const spd = (v, k = 1) => (v / 50) * k; // speed param (1..100) -> multiplier, 50 = 1x

  // ---------- parameter shorthands ----------
  const P = {
    color: (key, label, def) => ({ key, label, type: 'color', default: def }),
    colors: (key, label, def, max = 8) => ({ key, label, type: 'colors', default: def, min: 1, max }),
    range: (key, label, def, min = 1, max = 100, step = 1, unit = '') => ({ key, label, type: 'range', default: def, min, max, step, unit }),
    toggle: (key, label, def = false) => ({ key, label, type: 'toggle', default: def }),
    select: (key, label, def, options) => ({ key, label, type: 'select', default: def, options }),
  };
  const SPEED = P.range('speed', 'Speed', 50);

  const RAINBOW = ['#ff0040', '#ff8000', '#ffe000', '#00ff60', '#00c0ff', '#4000ff', '#d000ff'];

  const fill = (out, c) => { for (let i = 0; i < out.length; i++) out[i] = c; };

  const FIRE_PALETTES = {
    classic: ['#000000', '#600000', '#ff2000', '#ff8000', '#ffd040', '#ffffc0'],
    blue: ['#000000', '#000040', '#0030ff', '#00a0ff', '#80e0ff', '#ffffff'],
    green: ['#000000', '#002000', '#00a020', '#40ff40', '#c0ff80', '#ffffff'],
    purple: ['#000000', '#200030', '#8000ff', '#ff00c0', '#ff80ff', '#ffffff'],
  };

  // ---------- effects ----------
  const EFFECTS = [
    {
      id: 'static', name: 'Static', category: 'Basic', icon: '■',
      params: [P.color('color', 'Color', '#ff0050')],
      render(s, { p }, out) { fill(out, p.color); },
    },
    {
      id: 'gradient', name: 'Gradient', category: 'Basic', icon: '▤',
      params: [P.colors('colors', 'Colors', ['#ff0080', '#7000ff', '#00c8ff']), P.range('speed', 'Drift', 0, 0, 100), P.toggle('reverse', 'Reverse')],
      render(s, { t, p, u }, out) {
        const off = t * spd(p.speed, 0.15);
        for (let i = 0; i < out.length; i++) {
          const x = p.reverse ? 1 - u[i] : u[i];
          out[i] = p.speed > 0 ? gradient(p.colors, x * 0.999 + off, true) : gradient(p.colors, x, false);
        }
      },
    },
    {
      id: 'segments', name: 'Segments', category: 'Basic', icon: '◧',
      params: [P.colors('colors', 'Colors', ['#ff0050', '#00c8ff']), P.range('repeat', 'Repeat', 1, 1, 12, 1, '×'), P.range('rotate', 'Shift', 0, 0, 100, 1, '%'), P.toggle('soft', 'Soft edges'), P.toggle('reverse', 'Reverse')],
      render(s, { p }, out) {
        const n = out.length, cs = p.colors, k = cs.length;
        for (let i = 0; i < n; i++) {
          let x = ((i + 0.5) / n) * p.repeat + p.rotate / 100;
          if (p.reverse) x = -x;
          x = ((x % 1) + 1) % 1;
          out[i] = p.soft ? gradient(cs, x, true) : cs[Math.min(k - 1, Math.floor(x * k))];
        }
      },
    },
    {
      id: 'breathing', name: 'Breathing', category: 'Basic', icon: '◐',
      params: [P.colors('colors', 'Colors', ['#00c8ff', '#ff0080']), SPEED, P.range('floor', 'Minimum level', 0, 0, 60, 1, '%')],
      render(s, { t, p }, out) {
        const x = t * spd(p.speed, 0.35);
        const k = (1 - Math.cos(fract(x) * Math.PI * 2)) / 2;
        const c = p.colors[Math.floor(x) % p.colors.length];
        const lo = p.floor / 100;
        fill(out, scale(c, lo + (1 - lo) * k * k));
      },
    },
    {
      id: 'spectrum', name: 'Spectrum Cycle', category: 'Basic', icon: '◉',
      params: [SPEED, P.range('saturation', 'Saturation', 100, 0, 100, 1, '%')],
      render(s, { t, p }, out) { fill(out, hsv(t * spd(p.speed, 0.08), p.saturation / 100, 1)); },
    },
    {
      id: 'strobe', name: 'Strobe', category: 'Basic', icon: '✦',
      params: [P.colors('colors', 'Colors', ['#ffffff']), P.range('rate', 'Rate', 6, 1, 25, 1, ' Hz'), P.range('duty', 'Flash length', 25, 5, 90, 1, '%')],
      render(s, { t, p }, out) {
        const x = t * p.rate;
        const on = fract(x) < p.duty / 100;
        fill(out, on ? p.colors[Math.floor(x) % p.colors.length] : [0, 0, 0]);
      },
    },
    {
      id: 'rainbowWave', name: 'Rainbow Wave', category: 'Waves', icon: '🌈',
      params: [SPEED, P.range('scale', 'Wave size', 50, 5, 100), P.range('saturation', 'Saturation', 100, 0, 100, 1, '%'), P.toggle('reverse', 'Reverse')],
      render(s, { t, p, u }, out) {
        const sc = 2.2 - p.scale / 50; // number of rainbows across the span
        const off = t * spd(p.speed, 0.25) * (p.reverse ? -1 : 1);
        for (let i = 0; i < out.length; i++) out[i] = hsv(u[i] * sc - off, p.saturation / 100, 1);
      },
    },
    {
      id: 'colorWave', name: 'Color Wave', category: 'Waves', icon: '〰',
      params: [P.colors('colors', 'Colors', ['#ff0040', '#7a00ff', '#00e0ff']), SPEED, P.range('scale', 'Wave size', 50, 5, 100), P.toggle('reverse', 'Reverse')],
      render(s, { t, p, u }, out) {
        const sc = 2.2 - p.scale / 50;
        const off = t * spd(p.speed, 0.25) * (p.reverse ? -1 : 1);
        for (let i = 0; i < out.length; i++) out[i] = gradient(p.colors, u[i] * sc - off, true);
      },
    },
    {
      id: 'plasma', name: 'Plasma', category: 'Waves', icon: '◍',
      params: [SPEED, P.range('scale', 'Detail', 50, 5, 100), P.range('saturation', 'Saturation', 100, 0, 100, 1, '%')],
      render(s, { t, p, u }, out) {
        const ts = t * spd(p.speed, 0.6), k = p.scale / 10;
        for (let i = 0; i < out.length; i++) {
          const x = u[i] * k;
          const v = Math.sin(x + ts) + Math.sin(x * 0.7 - ts * 1.3) + Math.sin(x * 1.9 + ts * 0.6);
          out[i] = hsv(v / 6 + ts * 0.05, p.saturation / 100, 1);
        }
      },
    },
    {
      id: 'aurora', name: 'Aurora', category: 'Nature', icon: '❋',
      params: [P.colors('colors', 'Colors', ['#00ff90', '#00b0ff', '#8a2bff', '#ff2bd0']), SPEED, P.range('scale', 'Detail', 40, 5, 100)],
      render(s, { t, p, u }, out) {
        const ts = t * spd(p.speed, 0.12), k = p.scale / 12;
        for (let i = 0; i < out.length; i++) {
          const c = fbm(u[i] * k, ts);
          const b = clamp(fbm(u[i] * k * 1.7 + 30, ts * 1.6) * 1.8 - 0.35);
          out[i] = scale(gradient(p.colors, c * 1.6 - 0.2, false), 0.15 + 0.85 * b);
        }
      },
    },
    {
      id: 'fire', name: 'Fire', category: 'Nature', icon: '🔥',
      params: [P.select('palette', 'Palette', 'classic', [['classic', 'Classic'], ['blue', 'Blue flame'], ['green', 'Toxic'], ['purple', 'Arcane']]), SPEED, P.range('intensity', 'Intensity', 60, 10, 100)],
      render(s, { t, p, u }, out) {
        const pal = (FIRE_PALETTES[p.palette] || FIRE_PALETTES.classic).map(hexToRgb);
        const ts = t * spd(p.speed, 1.4), k = p.intensity / 100;
        for (let i = 0; i < out.length; i++) {
          const n = fbm(u[i] * 9, ts) * 0.75 + noise2(u[i] * 23 + 7, ts * 2.3) * 0.25;
          out[i] = gradient(pal, clamp(Math.pow(n, 1.6 - k) * (0.6 + k * 0.6)), false);
        }
      },
    },
    {
      id: 'ocean', name: 'Ocean', category: 'Nature', icon: '≋',
      params: [SPEED, P.colors('colors', 'Colors', ['#001a40', '#0060c0', '#00c8e0', '#a0fff0'])],
      render(s, { t, p, u }, out) {
        const ts = t * spd(p.speed, 0.4);
        for (let i = 0; i < out.length; i++) {
          const w = (Math.sin(u[i] * 7 - ts * 2) + Math.sin(u[i] * 13 + ts * 1.3)) / 4 + 0.5;
          out[i] = gradient(p.colors, clamp(w * 0.7 + fbm(u[i] * 5, ts) * 0.4), false);
        }
      },
    },
    {
      id: 'twinkle', name: 'Starfield', category: 'Particles', icon: '✧',
      params: [P.colors('colors', 'Star colors', ['#ffffff', '#80c0ff', '#ffd080']), P.color('background', 'Background', '#050010'), P.range('density', 'Density', 40), SPEED],
      create: n => ({ v: new Float32Array(n), c: new Uint8Array(n), up: new Uint8Array(n) }),
      render(s, { dt, p }, out) {
        const n = out.length, bg = p.background;
        const fade = dt * spd(p.speed, 1.6);
        for (let i = 0; i < n; i++) {
          if (s.up[i]) { s.v[i] += fade * 3; if (s.v[i] >= 1) { s.v[i] = 1; s.up[i] = 0; } }
          else s.v[i] = Math.max(0, s.v[i] - fade);
          if (s.v[i] === 0 && Math.random() < (p.density / 100) * dt * spd(p.speed, 1.2)) { s.up[i] = 1; s.c[i] = Math.floor(Math.random() * p.colors.length); }
          out[i] = mix(bg, p.colors[s.c[i] % p.colors.length], s.v[i]);
        }
      },
    },
    {
      id: 'ripple', name: 'Ripples', category: 'Particles', icon: '◎',
      params: [P.colors('colors', 'Colors', ['#00e0ff', '#ff00a0', '#ffe000']), P.color('background', 'Background', '#000000'), P.range('density', 'Frequency', 35), SPEED],
      create: () => ({ drops: [] }),
      render(s, { dt, p, u }, out) {
        const sp = spd(p.speed, 0.5);
        if (Math.random() < (p.density / 100) * dt * 4 && s.drops.length < 12)
          s.drops.push({ x: Math.random(), r: 0, c: p.colors[Math.floor(Math.random() * p.colors.length)] });
        s.drops.forEach(d => { d.r += dt * sp; });
        s.drops = s.drops.filter(d => d.r < 0.6);
        for (let i = 0; i < out.length; i++) {
          let c = p.background;
          for (const d of s.drops) {
            const dist = Math.abs(Math.abs(u[i] - d.x) - d.r);
            const k = clamp(1 - dist * 14) * (1 - d.r / 0.6);
            if (k > 0) c = mix(c, d.c, k);
          }
          out[i] = c;
        }
      },
    },
    {
      id: 'comet', name: 'Comet', category: 'Motion', icon: '☄',
      params: [P.color('color', 'Color', '#00e0ff'), P.color('background', 'Background', '#000000'), P.range('tail', 'Tail length', 35, 5, 100, 1, '%'), SPEED, P.toggle('rainbow', 'Rainbow head'), P.toggle('bounce', 'Bounce')],
      render(s, { t, p, u }, out) {
        const x = t * spd(p.speed, 0.45);
        const head = p.bounce ? 1 - Math.abs(fract(x / 2) * 2 - 1) : fract(x);
        const dir = p.bounce && fract(x / 2) >= 0.5 ? -1 : 1;
        const col = p.rainbow ? hsv(t * 0.1, 1, 1) : p.color;
        const tail = p.tail / 100;
        for (let i = 0; i < out.length; i++) {
          let d = (head - u[i]) * dir;
          if (!p.bounce) d = fract(d);
          const k = d >= 0 && d <= tail ? Math.pow(1 - d / tail, 2) : 0;
          out[i] = mix(p.background, col, k);
        }
      },
    },
    {
      id: 'marquee', name: 'Marquee', category: 'Motion', icon: '⋯',
      params: [P.colors('colors', 'Colors', ['#ff0000', '#000000']), P.range('size', 'Segment size', 20, 2, 100), SPEED, P.toggle('reverse', 'Reverse')],
      render(s, { t, p, u }, out) {
        const segs = 1 + (100 - p.size) / 8;
        const off = t * spd(p.speed, 0.3) * (p.reverse ? -1 : 1);
        for (let i = 0; i < out.length; i++) {
          const k = Math.floor(fract(u[i] - off) * segs * p.colors.length);
          out[i] = p.colors[((k % p.colors.length) + p.colors.length) % p.colors.length];
        }
      },
    },
    {
      id: 'police', name: 'Emergency', category: 'Motion', icon: '🚨',
      params: [P.color('a', 'Color A', '#ff0000'), P.color('b', 'Color B', '#0040ff'), SPEED],
      render(s, { t, p, u }, out) {
        const x = fract(t * spd(p.speed, 1.2));
        const side = x < 0.5 ? 0 : 1, ph = fract(x * 2);
        const on = ph < 0.15 || (ph > 0.25 && ph < 0.4);
        for (let i = 0; i < out.length; i++) {
          const mine = (u[i] < 0.5 ? 0 : 1) === side;
          out[i] = on && mine ? (side ? p.b : p.a) : [0, 0, 0];
        }
      },
    },
    {
      id: 'heartbeat', name: 'Heartbeat', category: 'Motion', icon: '♥',
      params: [P.color('color', 'Color', '#ff0030'), P.range('bpm', 'BPM', 70, 30, 180, 1, ' bpm')],
      render(s, { t, p }, out) {
        const x = fract(t * p.bpm / 60);
        const k = Math.max(Math.exp(-Math.pow((x - 0.08) * 22, 2)), 0.7 * Math.exp(-Math.pow((x - 0.3) * 22, 2)));
        fill(out, scale(p.color, 0.04 + 0.96 * k));
      },
    },
    // ----- reactive -----
    {
      id: 'audioSpectrum', name: 'Audio Spectrum', category: 'Reactive', icon: '▥', needs: 'audio',
      params: [P.colors('colors', 'Colors (low → high)', ['#ff0040', '#ff8000', '#00ff80', '#0080ff']), P.range('sensitivity', 'Sensitivity', 60), P.toggle('mirror', 'Mirror from center', true), P.color('background', 'Background', '#000000')],
      render(s, { p, u, audio }, out) {
        const bands = audio.bands, nb = bands.length, g = p.sensitivity / 35;
        for (let i = 0; i < out.length; i++) {
          const x = p.mirror ? Math.abs(u[i] - 0.5) * 2 : u[i];
          const f = x * (nb - 1), j = Math.floor(f);
          const v = clamp(lerp(bands[j] || 0, bands[Math.min(nb - 1, j + 1)] || 0, f - j) * g);
          out[i] = mix(p.background, gradient(p.colors, x, false), v);
        }
      },
    },
    {
      id: 'audioPulse', name: 'Beat Pulse', category: 'Reactive', icon: '◈', needs: 'audio',
      params: [P.colors('colors', 'Colors (change on beat)', ['#ff0060', '#00d0ff', '#a000ff', '#ffe000']), P.select('band', 'React to', 'bass', [['bass', 'Bass'], ['mid', 'Mids'], ['treble', 'Treble'], ['level', 'Everything']]), P.range('sensitivity', 'Sensitivity', 60), P.range('floor', 'Idle glow', 8, 0, 50, 1, '%')],
      create: () => ({ ci: 0, lastBeat: 0, env: 0 }),
      render(s, { p, audio, dt }, out) {
        const v = clamp(audio[p.band] * p.sensitivity / 35);
        s.env = Math.max(v, s.env - dt * 2.5);
        if (audio.beatId !== s.lastBeat) { s.lastBeat = audio.beatId; s.ci = (s.ci + 1) % p.colors.length; }
        const lo = p.floor / 100;
        fill(out, scale(p.colors[s.ci % p.colors.length], lo + (1 - lo) * s.env));
      },
    },
    {
      id: 'audioVu', name: 'VU Meter', category: 'Reactive', icon: '▮', needs: 'audio',
      params: [P.colors('colors', 'Colors', ['#00ff40', '#ffe000', '#ff0000']), P.range('sensitivity', 'Sensitivity', 60), P.toggle('mirror', 'Mirror from center', false), P.color('background', 'Background', '#000000')],
      create: () => ({ lvl: 0, peak: 0, pt: 0 }),
      render(s, { p, audio, dt }, out) {
        const v = clamp(audio.level * p.sensitivity / 30);
        s.lvl = v > s.lvl ? v : Math.max(v, s.lvl - dt * 1.5);
        if (s.lvl >= s.peak) { s.peak = s.lvl; s.pt = 0.4; } else { s.pt -= dt; if (s.pt < 0) s.peak = Math.max(0, s.peak - dt * 0.6); }
        const n = out.length;
        for (let i = 0; i < n; i++) {
          const x = p.mirror ? Math.abs((i + 0.5) / n - 0.5) * 2 : (i + 0.5) / n;
          const on = x <= s.lvl;
          const pk = Math.abs(x - s.peak) < 1 / n;
          out[i] = on || pk ? gradient(p.colors, x, false) : p.background;
        }
      },
    },
    {
      id: 'cpuLoad', name: 'CPU Load', category: 'Reactive', icon: '⚙', needs: 'cpu',
      params: [P.color('low', 'Low load color', '#00ff60'), P.range('lowAt', 'Low load (this color at or below)', 20, 0, 100, 1, '%'), P.color('mid', 'Medium load color', '#ffd000'), P.range('midAt', 'Medium load (this color at)', 50, 0, 100, 1, '%'), P.color('high', 'High load color', '#ff0020'), P.range('highAt', 'High load (this color at or above)', 85, 0, 100, 1, '%'), P.select('style', 'Style', 'color', [['color', 'Color shift'], ['meter', 'Meter bar']]), P.color('background', 'Meter background', '#000000')],
      render(s, { p, cpu, u }, out) {
        const stops = [[p.lowAt / 100, p.low], [p.midAt / 100, p.mid], [p.highAt / 100, p.high]].sort((a, b) => a[0] - b[0]);
        const at = x => {
          if (x <= stops[0][0]) return stops[0][1];
          for (let k = 0; k < 2; k++) if (x <= stops[k + 1][0]) return mix(stops[k][1], stops[k + 1][1], (x - stops[k][0]) / Math.max(1e-4, stops[k + 1][0] - stops[k][0]));
          return stops[2][1];
        };
        if (p.style === 'meter') for (let i = 0; i < out.length; i++) out[i] = u[i] <= cpu ? at(u[i]) : p.background;
        else fill(out, at(cpu));
      },
    },
    {
      id: 'screenAmbient', name: 'Screen Ambient', category: 'Reactive', icon: '▭', needs: 'screen',
      params: [P.select('mode', 'Mapping', 'spatial', [['spatial', 'Left → right across LEDs'], ['average', 'Whole screen average']]), P.range('saturation', 'Color boost', 40, 0, 100, 1, '%'), P.range('smoothing', 'Smoothing', 50, 0, 95, 1, '%')],
      create: n => ({ cur: Array.from({ length: n }, () => [0, 0, 0]) }),
      render(s, { p, screen, u, dt }, out) {
        const cols = screen.cols, nc = cols.length;
        const a = 1 - Math.pow(p.smoothing / 100, dt * 30);
        for (let i = 0; i < out.length; i++) {
          let c = p.mode === 'average' || !nc ? screen.avg : cols[Math.min(nc - 1, Math.floor(u[i] * nc))];
          const m = (c[0] + c[1] + c[2]) / 3, k = 1 + p.saturation / 40;
          c = [m + (c[0] - m) * k, m + (c[1] - m) * k, m + (c[2] - m) * k].map(v => clamp(v, 0, 255));
          s.cur[i] = mix(s.cur[i] || c, c, a);
          out[i] = s.cur[i];
        }
      },
    },
  ];

  const byId = Object.fromEntries(EFFECTS.map(e => [e.id, e]));

  function defaults(id) {
    const e = byId[id]; if (!e) return {};
    const o = {};
    e.params.forEach(p => { o[p.key] = Array.isArray(p.default) ? p.default.slice() : p.default; });
    return o;
  }

  // Merge stored params with defaults and convert colors to rgb arrays for rendering.
  function resolve(id, params) {
    const e = byId[id]; if (!e) return {};
    const o = {};
    e.params.forEach(p => {
      let v = params && params[p.key] !== undefined ? params[p.key] : p.default;
      if (p.type === 'color') v = hexToRgb(v);
      else if (p.type === 'colors') v = (Array.isArray(v) && v.length ? v : p.default).map(hexToRgb);
      else if (p.type === 'range') v = Number(v);
      o[p.key] = v;
    });
    return o;
  }

  // An effect instance renders n LEDs. positions: Float32Array of 0..1 positions (optional).
  function instance(id, n, positions) {
    const e = byId[id] || byId.static;
    const u = positions || Float32Array.from({ length: n }, (_, i) => (n <= 1 ? 0.5 : i / (n - 1)));
    const state = e.create ? e.create(n) : {};
    const out = new Array(n).fill([0, 0, 0]);
    return {
      id: e.id, n,
      render(ctx, p) {
        e.render(state, Object.assign({}, ctx, { p, u }), out);
        return out;
      },
    };
  }

  const SILENT_AUDIO = { bands: new Float32Array(16), level: 0, bass: 0, mid: 0, treble: 0, beatId: 0 };
  const BLACK_SCREEN = { avg: [0, 0, 0], cols: [] };

  return { EFFECTS, byId, defaults, resolve, instance, hsv, hexToRgb, rgbToHex, gradient, RAINBOW, SILENT_AUDIO, BLACK_SCREEN };
});
