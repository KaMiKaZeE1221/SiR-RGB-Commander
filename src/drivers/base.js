// Shared pieces for the built-in device drivers.
'use strict';

const MODE_FLAG = { SPEED: 1, DIR_LR: 2, DIR_UD: 4, DIR_HV: 8, BRIGHTNESS: 16, PER_LED: 32, SPECIFIC: 64, RANDOM: 128 };
const COLOR_MODE = { NONE: 0, PER_LED: 1, SPECIFIC: 2, RANDOM: 3 };

// A hardware mode description, in the shape the UI and engine expect.
function mode(name, value, o = {}) {
  return Object.assign({
    name, value, flags: 0, speedMin: 0, speedMax: 0, brightnessMin: 0, brightnessMax: 0,
    colorsMin: 0, colorsMax: 0, speed: 0, brightness: 0, direction: 0, colorMode: COLOR_MODE.NONE, colors: [],
  }, o);
}

const sleep = ms => new Promise(r => setTimeout(r, ms));
const sleepSync = ms => { const end = Date.now() + ms; while (Date.now() < end) { /* spin */ } };

// Base class every driver extends.
class RGBDevice {
  constructor() {
    this.name = ''; this.vendor = ''; this.type = 'Unknown'; this.description = '';
    this.location = ''; this.serial = ''; this.version = '';
    this.zones = []; // { name, type(0 single/1 linear/2 matrix), ledsCount, ledsMin, ledsMax }
    this.modes = []; // hardware modes; index 0 is always "Direct" when per-LED control exists
    this.minFrameMs = 0; // rate limit for slow buses (I2C)
    this._last = 0;
  }
  get ledCount() { return this.zones.reduce((a, z) => a + z.ledsCount, 0); }
  // --- to implement ---
  setDirect() {}
  setColors(/* array of [r,g,b] */) {}
  setHardwareMode(/* mode, {colors, speed, brightness, direction} */) {}
  resizeZone(/* zoneIndex, count */) { return false; }
  close() {}
}

module.exports = { RGBDevice, mode, MODE_FLAG, COLOR_MODE, sleep, sleepSync };
