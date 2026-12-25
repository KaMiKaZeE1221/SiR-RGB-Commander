'use strict';
const { contextBridge, ipcRenderer } = require('electron');

const on = ch => cb => { const f = (e, d) => cb(d); ipcRenderer.on(ch, f); return () => ipcRenderer.removeListener(ch, f); };

contextBridge.exposeInMainWorld('rgb', {
  invoke: (ch, data) => ipcRenderer.invoke(ch, data),
  sendAudio: data => ipcRenderer.send('audio:data', data),
  onState: on('state'),
  onStatus: on('status'),
  onFrame: on('frame'),
  onToast: on('toast'),
  onAudioNeed: on('audio:need'),
  onAudioState: on('audioState'),
  onAudioLevel: on('audioLevel'),
  onWinState: on('win:state'),
  onVisible: on('win:visible'),
});
