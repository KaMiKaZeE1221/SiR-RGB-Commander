// Driver registry. To support a new device, add a driver module exporting
// { name, detect(settings) -> (RGBDevice | { error })[] } and list its file name here.
// Each driver runs in its own worker thread, so a slow bus never holds up the others.
'use strict';
const { execFileSync } = require('child_process');

const DRIVER_FILES = [
  'asus-aura-usb',
  'msi-gpu-amd',
  'logitech-hidpp',
  'creative-ae5',
  'thermaltake-psu',
  'hyperx-mkw100',
  'asus-aura-keyboard',
  'corsair-commander-core',
];

function boardName() {
  try {
    const out = execFileSync('reg.exe', ['query', 'HKLM\\HARDWARE\\DESCRIPTION\\System\\BIOS', '/v', 'BaseBoardProduct'], { windowsHide: true, encoding: 'utf8' });
    const m = /BaseBoardProduct\s+REG_SZ\s+(.+)/.exec(out);
    if (m) return 'ASUS ' + m[1].trim();
  } catch { /* ignore */ }
  return 'ASUS Aura Motherboard';
}

let cachedBoard = null;
function detectSettings(extra = {}) {
  if (!cachedBoard) cachedBoard = boardName();
  return Object.assign({ boardName: cachedBoard, argbDefault: 30, zoneSizes: {} }, extra);
}

function load(file) { return require('./' + file); }

module.exports = { DRIVER_FILES, detectSettings, load };
