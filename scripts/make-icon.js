// 앱 아이콘 원본(1024px PNG)을 그린다. 의존성 없이 zlib만 쓴다.
// 흰 둥근 사각형 + 빨간 머리띠 + 달력 칸 점. `npm run icons` 로 각 크기 아이콘을 만든다.
'use strict';
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const N = 1024;
const px = Buffer.alloc(N * N * 4);
const S = 4; // 가장자리를 부드럽게 하려고 픽셀마다 4x4 표본

function roundRect(x, y, x0, y0, x1, y1, r) {
  if (x < x0 || x > x1 || y < y0 || y > y1) return false;
  const cx = Math.min(Math.max(x, x0 + r), x1 - r);
  const cy = Math.min(Math.max(y, y0 + r), y1 - r);
  return (x - cx) ** 2 + (y - cy) ** 2 <= r * r;
}
const WHITE = [255, 255, 255], RED = [235, 87, 87], INK = [55, 53, 47], LINE = [224, 224, 222], BLUE = [35, 131, 226];
function color(x, y) {
  const m = 64, r = 210;
  if (!roundRect(x, y, m, m, N - m, N - m, r)) return null;
  if (!roundRect(x, y, m + 10, m + 10, N - m - 10, N - m - 10, r - 10)) return LINE;
  if (y < 330) return RED;
  // 3x3 달력 칸 점
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) {
    const cx = 300 + j * 212, cy = 480 + i * 170;
    if ((x - cx) ** 2 + (y - cy) ** 2 <= 46 ** 2) return i === 1 && j === 1 ? BLUE : INK;
  }
  return WHITE;
}
for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
  let r = 0, g = 0, b = 0, a = 0;
  for (let sy = 0; sy < S; sy++) for (let sx = 0; sx < S; sx++) {
    const c = color(x + (sx + 0.5) / S, y + (sy + 0.5) / S);
    if (c) { r += c[0]; g += c[1]; b += c[2]; a++; }
  }
  const o = (y * N + x) * 4;
  if (a) { px[o] = r / a; px[o + 1] = g / a; px[o + 2] = b / a; px[o + 3] = (a / (S * S)) * 255; }
}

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
const raw = Buffer.alloc(N * (N * 4 + 1));
for (let y = 0; y < N; y++) px.copy(raw, y * (N * 4 + 1) + 1, y * N * 4, (y + 1) * N * 4);
const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(N, 0); ihdr.writeUInt32BE(N, 4); ihdr[8] = 8; ihdr[9] = 6;
const png = Buffer.concat([
  Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
  chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0)),
]);
const out = path.join(__dirname, 'app-icon.png');
fs.writeFileSync(out, png);
console.log('wrote', out);
