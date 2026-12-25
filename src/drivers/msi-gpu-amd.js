// MSI Radeon "Gaming X/Z Trio" GPUs: RGB MCU at I2C address 0x68, reached through
// the AMD display driver's I2C interface (ADL, atiadlxx.dll). No extra drivers needed.
'use strict';
const koffi = require('koffi');
const { RGBDevice, mode, MODE_FLAG, COLOR_MODE } = require('./base');

const ADDR = 0x68;
const REG = { MODE: 0x22, UNKNOWN: 0x26, R1: 0x30, G1: 0x31, B1: 0x32, R2: 0x27, G2: 0x28, B2: 0x29, R3: 0x2A, G3: 0x2B, B3: 0x2C, BRIGHTNESS: 0x36, SPEED: 0x38 };
const BRIGHT_MULT = 20;
const SPEEDS = [0x04, 0x02, 0x01];

// AMD device id -> MSI subsystem ids with this RGB controller
const CARDS = {
  0x3951: 'MSI Radeon RX 6800 XT Gaming X Trio', 0x3953: 'MSI Radeon RX 6800 XT Gaming Z Trio', 0x3961: 'MSI Radeon RX 6800 Gaming X Trio',
  0x3956: 'MSI Radeon RX 6800 Gaming Z Trio', 0x3952: 'MSI Radeon RX 6900 XT Gaming X Trio', 0x3955: 'MSI Radeon RX 6950 XT Gaming X Trio',
  0x3981: 'MSI Radeon RX 6700 XT Gaming X', 0x3990: 'MSI Radeon RX 6750 XT Gaming X Trio', 0x5020: 'MSI Radeon RX 6600 XT Gaming X',
  0x5026: 'MSI Radeon RX 6650 XT Gaming X', 0xC810: 'MSI Radeon RX 5600 XT Gaming X', 0x5200: 'MSI Radeon RX 7900 XTX Gaming X Trio',
  0x5201: 'MSI Radeon RX 7900 XT Gaming Trio Classic',
};

const HW_MODES = [
  ['Off', 0x01, 0], ['Static', 0x13, 1], ['Rainbow', 0x08, 0], ['Raindrop', 0x1A, 1], ['Magic', 0x07, 1], ['Patrolling', 0x05, 1],
  ['Streaming', 0x06, 1], ['Lightning', 0x15, 1], ['Wave', 0x1F, 1], ['Meteor', 0x16, 1], ['Stack', 0x0D, 1], ['Rhythm', 0x0B, 1],
  ['Flowing', 0x09, 1], ['Whirling', 0x0F, 1], ['Twisting', 0x11, 1], ['Laminating', 0x1D, 1], ['Fade In', 0x14, 2],
  ['Breathing', 0x04, 1], ['Flashing', 0x02, 1], ['Double Flashing', 0x03, 1],
];

let ADL = null;
function loadADL() {
  if (ADL) return ADL;
  const lib = koffi.load('atiadlxx.dll');
  const msvcrt = koffi.load('msvcrt.dll');
  const malloc = msvcrt.func('void *malloc(size_t size)');
  const MallocCb = koffi.proto('void * __stdcall ADL_MALLOC(int size)');
  const ADLI2C = koffi.struct('ADLI2C', { iSize: 'int', iLine: 'int', iAddress: 'int', iOffset: 'int', iAction: 'int', iSpeed: 'int', iDataSize: 'int', pcData: 'void *' });
  const AdapterInfoX2 = koffi.struct('AdapterInfoX2', {
    iSize: 'int', iAdapterIndex: 'int', strUDID: koffi.array('char', 256, 'String'), iBusNumber: 'int', iDeviceNumber: 'int', iFunctionNumber: 'int', iVendorID: 'int',
    strAdapterName: koffi.array('char', 256, 'String'), strDisplayName: koffi.array('char', 256, 'String'), iPresent: 'int', iExist: 'int',
    strDriverPath: koffi.array('char', 256, 'String'), strDriverPathExt: koffi.array('char', 256, 'String'), strPNPString: koffi.array('char', 256, 'String'),
    iOSDisplayIndex: 'int', iInfoMask: 'int', iInfoValue: 'int',
  });
  const create = lib.func('int ADL2_Main_Control_Create(ADL_MALLOC *cb, int enumConnected, _Out_ void **ctx)');
  const infoX4 = lib.func('int ADL2_Adapter_AdapterInfoX4_Get(void *ctx, int index, _Out_ int *num, _Out_ void **info)');
  const i2c = lib.func('int ADL2_Display_WriteAndReadI2C(void *ctx, int index, _Inout_ ADLI2C *i2c)');
  const cb = koffi.register(size => malloc(size), koffi.pointer(MallocCb));
  const out = [null];
  if (create(cb, 1, out) !== 0) throw new Error('ADL2_Main_Control_Create failed');
  ADL = { ctx: out[0], infoX4, i2c, AdapterInfoX2, ADLI2C, malloc };
  return ADL;
}

class MSIGpu extends RGBDevice {
  constructor(adapterIndex, name, pnp) {
    super();
    this.adl = loadADL();
    this.adapter = adapterIndex;
    this.name = name; this.vendor = 'MSI'; this.type = 'GPU';
    this.description = 'MSI GPU RGB controller over AMD ADL I2C';
    this.location = `I2C: AMD ADL adapter ${adapterIndex}, address 0x68`;
    // In static mode this controller refreshes its LEDs only in bursts, seconds apart (tested on the
    // user's card), so animated software effects use the matching built-in animation (hwAssist).
    this.hwAssist = true;
    this.minFrameMs = 33; // the I2C bus is slow; ~30 updates per second max
    this.buf = this.adl.malloc(16);
    this.zones = [{ name: 'GPU', type: 0, ledsCount: 1, ledsMin: 1, ledsMax: 1 }];
    const bright = { brightnessMin: 0, brightnessMax: 5, brightness: 5 };
    this.modes = [mode('Direct', 0x13, Object.assign({ flags: MODE_FLAG.PER_LED, colorMode: COLOR_MODE.PER_LED }, bright))].concat(HW_MODES.map(([n, v, c]) => mode(n, v, Object.assign(
      { flags: (v !== 0x01 ? MODE_FLAG.BRIGHTNESS : 0) | (v !== 0x01 && v !== 0x13 ? MODE_FLAG.SPEED : 0) | (c ? MODE_FLAG.SPECIFIC : 0), speedMin: 0, speedMax: 2, speed: 1 },
      v !== 0x01 ? bright : {}, c ? { colorMode: COLOR_MODE.SPECIFIC, colorsMin: c, colorsMax: c, colors: c === 2 ? [[255, 0, 0], [0, 0, 255]] : [[255, 0, 0]] } : {}))));
    // sanity check: the MCU answers a read of its mode register
    if (this.read(REG.MODE) < 0) throw new Error('RGB controller did not answer on I2C 0x68');
    this.direct = false;
    this.last = null;
  }

  _xfer(action, offset, data) {
    const { ADLI2C } = this.adl;
    const req = { iSize: koffi.sizeof(ADLI2C), iLine: 1, iAddress: ADDR << 1, iOffset: offset, iAction: action, iSpeed: 100, iDataSize: data.length, pcData: this.buf };
    koffi.encode(this.buf, 'uint8_t', data, data.length);
    const r = this.adl.i2c(this.adl.ctx, this.adapter, req);
    return r === 0 ? koffi.decode(this.buf, 'uint8_t', data.length) : null;
  }
  read(reg) { const r = this._xfer(1, reg, [0]); return r ? r[0] : -1; }
  write(reg, val) { this._xfer(2, 0, [reg, val]); }

  setDirect() {
    this.write(REG.BRIGHTNESS, 5 * BRIGHT_MULT);
    this.write(REG.MODE, 0x13);
    this.direct = true; this.last = null;
  }

  setColors(colors) {
    if (!this.direct) this.setDirect();
    const c = colors[0] || [0, 0, 0];
    if (this.last && this.last[0] === c[0] && this.last[1] === c[1] && this.last[2] === c[2]) return;
    this.write(REG.UNKNOWN, 0x00);
    this.write(REG.R1, c[0]); this.write(REG.G1, c[1]); this.write(REG.B1, c[2]);
    this.last = c.slice();
  }

  setHardwareMode(m, opts = {}) {
    this.direct = false;
    const cols = opts.colors && opts.colors.length ? opts.colors : m.colors;
    if (m.colorMode === COLOR_MODE.SPECIFIC) {
      this.write(REG.UNKNOWN, 0x00);
      if (m.value === 0x14) { const [a, b] = [cols[0], cols[1] || cols[0]]; this.write(REG.R2, a[0]); this.write(REG.G2, a[1]); this.write(REG.B2, a[2]); this.write(REG.R3, b[0]); this.write(REG.G3, b[1]); this.write(REG.B3, b[2]); }
      else { const a = cols[0]; this.write(REG.R1, a[0]); this.write(REG.G1, a[1]); this.write(REG.B1, a[2]); }
    }
    if (m.flags & MODE_FLAG.BRIGHTNESS) this.write(REG.BRIGHTNESS, Math.max(0, Math.min(5, opts.brightness ?? m.brightness)) * BRIGHT_MULT);
    if (m.flags & MODE_FLAG.SPEED) this.write(REG.SPEED, SPEEDS[Math.max(0, Math.min(2, opts.speed ?? m.speed))]);
    this.write(REG.MODE, m.value);
  }
}

function detect() {
  let adl;
  try { adl = loadADL(); } catch { return []; } // no AMD driver installed
  const num = [0], info = [null];
  if (adl.infoX4(adl.ctx, -1, num, info) !== 0 || !num[0]) return [];
  const list = koffi.decode(info[0], adl.AdapterInfoX2, num[0]);
  const out = [], buses = new Set();
  for (const a of list) {
    if (buses.has(a.iBusNumber)) continue;
    buses.add(a.iBusNumber);
    const m = /VEN_([0-9A-F]{4}).*DEV_([0-9A-F]{4}).*SUBSYS_([0-9A-F]{4})([0-9A-F]{4})/i.exec(a.strPNPString);
    if (!m || m[1].toUpperCase() !== '1002' || m[4].toUpperCase() !== '1462') continue;
    const name = CARDS[parseInt(m[3], 16)];
    if (!name) continue;
    try { out.push(new MSIGpu(a.iAdapterIndex, name, a.strPNPString)); } catch (e) { out.push({ error: `${name}: ${e.message}` }); }
  }
  return out;
}

module.exports = { detect, name: 'MSI GPU (AMD)' };
