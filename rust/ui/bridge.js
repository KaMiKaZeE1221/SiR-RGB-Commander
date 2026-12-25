// Bridge between the UI and the Rust core: exposes the same window.rgb API the UI has always used.
(function () {
  'use strict';
  const T = window.__TAURI__;
  const on = ch => cb => {
    let off = null, dead = false;
    T.event.listen(ch, e => cb(e.payload)).then(u => { if (dead) u(); else off = u; });
    return () => { dead = true; if (off) off(); };
  };
  window.rgb = {
    invoke: (channel, data) => T.core.invoke('ipc', { channel, data: data === undefined ? null : data }),
    sendAudio: () => {},
    onState: on('state'),
    onStatus: on('status'),
    onFrame: on('frame'),
    onToast: on('toast'),
    onAudioNeed: on('audio:need'),
    onAudioState: on('audioState'),
    onAudioLevel: on('audioLevel'),
    onWinState: on('win:state'),
    onVisible: on('win:visible'),
    onUpdate: on('update:progress'),
  };
  // Frameless window: drag it by the title bar (everything except its buttons and controls).
  document.addEventListener('mousedown', e => {
    if (e.button !== 0 || e.detail > 1) return;
    const bar = e.target.closest('.titlebar');
    if (!bar || e.target.closest('.title-right,.profile-pill,button,input,select')) return;
    T.window.getCurrentWindow().startDragging();
  });
})();
