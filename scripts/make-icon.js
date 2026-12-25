// Generates assets/icon.png and assets/icon.ico (rainbow ring on a dark rounded tile). No dependencies.
'use strict';
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const FX = require('../src/effects');

function crc32(buf) {
  let c, crc = 0xffffffff;
  for (let n = 0; n < buf.length; n++) {
    c = (crc ^ buf[n]) & 0xff;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    crc = (crc >>> 8) ^ c;
  }
  return (crc ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type), data]);
  const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}
function png(size, px) {
  const raw = Buffer.alloc((size * 4 + 1) * size);
  for (let y = 0; y < size; y++) { raw[y * (size * 4 + 1)] = 0; px.copy(raw, y * (size * 4 + 1) + 1, y * size * 4, (y + 1) * size * 4); }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0); ihdr.writeUInt32BE(size, 4); ihdr[8] = 8; ihdr[9] = 6;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
}

function render(size) {
  const px = Buffer.alloc(size * size * 4);
  const SS = 4;
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    let r = 0, g = 0, b = 0, a = 0;
    for (let sy = 0; sy < SS; sy++) for (let sx = 0; sx < SS; sx++) {
      const u = (x + (sx + 0.5) / SS) / size * 2 - 1, v = (y + (sy + 0.5) / SS) / size * 2 - 1;
      // rounded square tile
      const q = 0.78, rad = 0.22;
      const dx = Math.max(Math.abs(u) - q + rad, 0), dy = Math.max(Math.abs(v) - q + rad, 0);
      const inTile = Math.hypot(dx, dy) <= rad + 0.18;
      if (!inTile) continue;
      let c = [14, 16, 26];
      const d = Math.hypot(u, v);
      const ang = Math.atan2(v, u) / (Math.PI * 2) + 0.5;
      if (d > 0.42 && d < 0.66) c = FX.hsv(ang, 0.85, 1);
      else if (d >= 0.66 && d < 0.8) { const k = 1 - (d - 0.66) / 0.14; const h = FX.hsv(ang, 0.9, 1); c = [c[0] + (h[0] - c[0]) * k * 0.35, c[1] + (h[1] - c[1]) * k * 0.35, c[2] + (h[2] - c[2]) * k * 0.35]; }
      else if (d < 0.24) c = [240, 240, 255];
      r += c[0]; g += c[1]; b += c[2]; a += 255;
    }
    const n = SS * SS, o = (y * size + x) * 4;
    const cov = a / n;
    px[o] = cov ? r / (a / 255) : 0; px[o + 1] = cov ? g / (a / 255) : 0; px[o + 2] = cov ? b / (a / 255) : 0; px[o + 3] = cov;
  }
  return png(size, px);
}

const out = path.join(__dirname, '..', 'assets');
fs.mkdirSync(out, { recursive: true });
const sizes = [256, 64, 48, 32, 16];
const pngs = sizes.map(render);
fs.writeFileSync(path.join(out, 'icon.png'), pngs[0]);
// ICO container with embedded PNGs
const head = Buffer.alloc(6); head.writeUInt16LE(0, 0); head.writeUInt16LE(1, 2); head.writeUInt16LE(sizes.length, 4);
let offset = 6 + 16 * sizes.length;
const dir = sizes.map((s, i) => {
  const e = Buffer.alloc(16);
  e[0] = s >= 256 ? 0 : s; e[1] = s >= 256 ? 0 : s; e.writeUInt16LE(1, 4); e.writeUInt16LE(32, 6);
  e.writeUInt32LE(pngs[i].length, 8); e.writeUInt32LE(offset, 12); offset += pngs[i].length;
  return e;
});
fs.writeFileSync(path.join(out, 'icon.ico'), Buffer.concat([head, ...dir, ...pngs]));
console.log('icons written to', out);
