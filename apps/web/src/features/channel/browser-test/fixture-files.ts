// Files the channel's browser fixtures serve: plain PNGs of the size their
// name gives (`banner-1600x400.png`), an SVG without a size, and two short
// VP8 videos of two grey frames each, 16:9 (`clip-640x360.webm`) and 4:3
// (`clip-480x360.webm`).
import { readFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';

function crc32(bytes: Buffer): number {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) {
      crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type: string, data: Buffer): Buffer {
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const sum = Buffer.alloc(4);
  sum.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, sum]);
}

/** A plain grey PNG of this size. */
function png(width: number, height: number): Buffer {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 0, 0, 0, 0], 8);
  const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(width, 160)]);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(Buffer.concat(Array(height).fill(row)))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// An SVG with a viewBox and no width or height, as design tools export it.
const SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect x="8" y="8" width="48" height="48" rx="12" fill="#888"/></svg>';

const VIDEOS = new Set(['clip-640x360.webm', 'clip-480x360.webm']);

export function file(id: string): { body: Buffer; contentType: string } {
  if (VIDEOS.has(id)) {
    const video = new URL(`./${id}`, import.meta.url);
    return { body: readFileSync(video), contentType: 'video/webm' };
  }
  if (id.endsWith('.svg')) {
    return { body: Buffer.from(SVG), contentType: 'image/svg+xml' };
  }
  const [width, height] = (
    id.match(/(\d+)x(\d+)/)?.slice(1) ?? ['256', '256']
  ).map(Number);
  return { body: png(width, height), contentType: 'image/png' };
}
