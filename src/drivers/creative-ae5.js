// Creative Sound BlasterX AE-5 / AE-5 Plus: 5 onboard APA102 LEDs + an ARGB (WS2812B) header,
// driven through an IOCTL on Creative's own audio driver interface (#GPDHDA).
'use strict';
const koffi = require('koffi');
const { execFileSync } = require('child_process');
const { RGBDevice, mode, MODE_FLAG, COLOR_MODE } = require('./base');

const IOCTL = 0x77772400;
const CMD_SIZE = 1044;
const INTERNAL = 5;

let K = null;
function k32() {
  if (K) return K;
  const lib = koffi.load('kernel32.dll');
  K = {
    CreateFileW: lib.func('void * __stdcall CreateFileW(str16 name, uint32_t access, uint32_t share, void *sec, uint32_t disp, uint32_t flags, void *tmpl)'),
    DeviceIoControl: lib.func('bool __stdcall DeviceIoControl(void *h, uint32_t code, uint8_t *inBuf, uint32_t inLen, _Out_ uint8_t *outBuf, uint32_t outLen, _Out_ uint32_t *ret, void *ov)'),
    CloseHandle: lib.func('bool __stdcall CloseHandle(void *h)'),
    GetLastError: lib.func('uint32_t __stdcall GetLastError()'),
  };
  return K;
}

// Find the Creative HD Audio interface path in the registry (DeviceClasses\*\##?#HDAUDIO#FUNC_01&VEN_1102&DEV_0011...\#GPDHDA)
function findInterfacePath() {
  let out = '';
  try { out = execFileSync('reg.exe', ['query', 'HKLM\\SYSTEM\\CurrentControlSet\\Control\\DeviceClasses', '/s', '/k', '/f', 'GPDHDA'], { windowsHide: true, encoding: 'utf8' }); } catch { return null; }
  for (const line of out.split(/\r?\n/)) {
    const m = /\\(##\?#[^\\]*VEN_1102&DEV_0011[^\\]*)\\#GPDHDA$/i.exec(line.trim());
    if (m) return '\\\\?\\' + m[1].slice(4).toLowerCase() + '\\gpdhda';
  }
  return null;
}

function hasAE5Pci() {
  try {
    const out = execFileSync('powershell.exe', ['-NoProfile', '-Command', "(Get-PnpDevice -PresentOnly | ? InstanceId -match 'PCI\\\\VEN_1102&DEV_0012').InstanceId"], { windowsHide: true, encoding: 'utf8' });
    const id = out.trim().split(/\r?\n/)[0] || '';
    return id ? { plus: /SUBSYS_01911102/i.test(id), id } : null;
  } catch { return null; }
}

class CreativeAE5 extends RGBDevice {
  constructor(path, pci, settings) {
    super();
    const k = k32();
    this.k = k;
    this.h = k.CreateFileW(path, 0xC0000000, 3, null, 3, 0, null);
    if (!this.h || koffi.address(this.h) === 0xFFFFFFFFFFFFFFFFn || koffi.address(this.h) === BigInt(-1)) {
      throw new Error(`Could not open Creative driver interface (error ${k.GetLastError()})`);
    }
    this.name = pci.plus ? 'Creative Sound BlasterX AE-5 Plus' : 'Creative Sound BlasterX AE-5';
    this.vendor = 'Creative Labs'; this.type = 'Sound card';
    this.description = 'Creative AE-5 LED controller';
    this.location = `PCI: ${pci.id}`;
    const ext = (settings.zoneSizes || {})['Addressable RGB Header'] ?? 0;
    this.zones = [
      { name: 'Internal', type: 1, ledsCount: INTERNAL, ledsMin: INTERNAL, ledsMax: INTERNAL },
      { name: 'Addressable RGB Header', type: 1, ledsCount: ext, ledsMin: 0, ledsMax: 100 },
    ];
    this.modes = [mode('Direct', 0, { flags: MODE_FLAG.PER_LED, colorMode: COLOR_MODE.PER_LED })];
    this.inBuf = Buffer.alloc(CMD_SIZE); this.outBuf = Buffer.alloc(CMD_SIZE);
  }

  _send(command, colors) {
    const b = this.inBuf; b.fill(0);
    const n = colors.length;
    b[0] = command; b[12] = n;
    const len = n * 4; b[16] = len & 0xFF; b[17] = (len >> 8) & 0xFF;
    for (let i = 0; i < n; i++) {
      const c = colors[i], o = 20 + i * 4;
      if (command === 0x02) { b[o] = c[2]; b[o + 1] = c[0]; b[o + 2] = c[1]; b[o + 3] = 0; } // WS2812B strip: B R G
      else { b[o] = c[0]; b[o + 1] = c[1]; b[o + 2] = c[2]; b[o + 3] = 0xFF; } // APA102 onboard
    }
    return this.k.DeviceIoControl(this.h, IOCTL, b, CMD_SIZE, this.outBuf, CMD_SIZE, [0], null);
  }

  setDirect() {}
  setColors(colors) {
    const internal = colors.slice(0, INTERNAL);
    this._send(0x03, internal);
    this._send(0x03, internal); // the card sometimes drops the first frame; the vendor app also sends it twice
    const ext = this.zones[1].ledsCount;
    if (ext > 0) this._send(0x02, colors.slice(INTERNAL, INTERNAL + ext));
  }
  setHardwareMode() {}
  resizeZone(zi, n) { if (zi !== 1) return false; this.zones[1].ledsCount = Math.max(0, Math.min(100, n)); return true; }
  close() { try { this.k.CloseHandle(this.h); } catch { /* ignore */ } }
}

function detect(settings) {
  const pci = hasAE5Pci();
  if (!pci) return [];
  const path = findInterfacePath();
  if (!path) return [{ error: 'Sound BlasterX AE-5 found, but Creative\'s driver interface is missing (install the Creative AE-5 driver)' }];
  try { return [new CreativeAE5(path, pci, settings)]; } catch (e) { return [{ error: `AE-5: ${e.message}` }]; }
}

module.exports = { detect, name: 'Creative AE-5' };
