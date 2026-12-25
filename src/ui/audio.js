// System audio (loopback) analyser for the audio-reactive effects.
// Captures what is playing on the PC, splits it into 16 log-spaced bands and detects beats.
(function () {
  'use strict';
  let ctx = null, stream = null, analyser = null, timer = null, data = null;
  let beatId = 0, lastBeat = 0, bassAvg = 0;
  const NB = 16, smooth = new Float32Array(NB);
  let lvlS = 0, bassS = 0, midS = 0, trebS = 0;

  async function start() {
    if (stream) return true;
    try {
      stream = await navigator.mediaDevices.getDisplayMedia({ audio: true, video: { width: 1, height: 1, frameRate: 1 } });
      stream.getVideoTracks().forEach(t => t.stop());
      if (!stream.getAudioTracks().length) throw new Error('No audio track');
      ctx = new AudioContext();
      const src = ctx.createMediaStreamSource(stream);
      analyser = ctx.createAnalyser();
      analyser.fftSize = 2048;
      analyser.smoothingTimeConstant = 0.55;
      src.connect(analyser);
      data = new Float32Array(analyser.frequencyBinCount);
      timer = setInterval(tick, 16);
      window.dispatchEvent(new CustomEvent('audio-state', { detail: true }));
      return true;
    } catch (e) {
      console.warn('audio capture failed', e);
      stop();
      window.dispatchEvent(new CustomEvent('audio-state', { detail: false, error: e.message }));
      return false;
    }
  }

  function stop() {
    clearInterval(timer); timer = null;
    if (stream) stream.getTracks().forEach(t => t.stop());
    if (ctx) ctx.close().catch(() => {});
    stream = null; ctx = null; analyser = null;
    window.rgb && window.rgb.sendAudio({ bands: new Array(NB).fill(0), level: 0, bass: 0, mid: 0, treble: 0, beatId });
    window.dispatchEvent(new CustomEvent('audio-state', { detail: false }));
  }

  function energy(fLo, fHi) {
    const hz = ctx.sampleRate / 2 / data.length;
    const a = Math.max(1, Math.floor(fLo / hz)), b = Math.min(data.length - 1, Math.ceil(fHi / hz));
    let s = 0;
    for (let i = a; i <= b; i++) s += Math.pow(10, data[i] / 20);
    return s / (b - a + 1);
  }
  // Map linear magnitude to roughly 0..1 using a dB window.
  const norm = v => Math.max(0, Math.min(1, (20 * Math.log10(v + 1e-9) + 70) / 55));

  function tick() {
    if (!analyser) return;
    analyser.getFloatFrequencyData(data);
    const bands = new Array(NB);
    for (let i = 0; i < NB; i++) {
      const lo = 40 * Math.pow(16000 / 40, i / NB), hi = 40 * Math.pow(16000 / 40, (i + 1) / NB);
      const v = norm(energy(lo, hi));
      smooth[i] = v > smooth[i] ? v : smooth[i] * 0.82 + v * 0.18;
      bands[i] = smooth[i];
    }
    const bassRaw = energy(30, 150), bass = norm(bassRaw), mid = norm(energy(150, 2000)), treble = norm(energy(2000, 16000));
    const level = Math.max(bass, mid, treble * 0.9);
    const k = (prev, v) => (v > prev ? v : prev * 0.85 + v * 0.15);
    bassS = k(bassS, bass); midS = k(midS, mid); trebS = k(trebS, treble); lvlS = k(lvlS, level);
    // Beat: bass energy jumps well above its running average.
    const now = performance.now();
    if (bassRaw > bassAvg * 1.45 && bass > 0.35 && now - lastBeat > 220) { beatId++; lastBeat = now; }
    bassAvg = bassAvg * 0.93 + bassRaw * 0.07;
    window.rgb.sendAudio({ bands, level: lvlS, bass: bassS, mid: midS, treble: trebS, beatId });
    window.__audioLevels = { bands, level: lvlS };
  }

  window.SiRAudio = { start, stop, get active() { return !!stream; } };
})();
