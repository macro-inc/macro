import { expect, test } from 'bun:test';
import { rms, wav, windower } from '../audio.ts';

test('windows of one stream overlap by the window less the step, however the stream is chunked', () => {
  const cut = windower(10, 8);
  const bytes = Array.from({ length: 26 }, (_, index) => index);
  const windows = [
    ...cut(Uint8Array.from(bytes.slice(0, 7))),
    ...cut(Uint8Array.from(bytes.slice(7, 19))),
    ...cut(Uint8Array.from(bytes.slice(19, 26))),
  ].map((window) => [...window]);

  expect(windows).toEqual([
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
    [8, 9, 10, 11, 12, 13, 14, 15, 16, 17],
    [16, 17, 18, 19, 20, 21, 22, 23, 24, 25],
  ]);
});

test('a step longer than its window is refused', () => {
  expect(() => windower(10, 11)).toThrow();
});

test('silence has no energy; a full-scale square wave has its amplitude', () => {
  expect(rms(new Uint8Array(64))).toBe(0);
  const square = new Uint8Array(8);
  const view = new DataView(square.buffer);
  [1000, -1000, 1000, -1000].forEach((sample, index) => {
    view.setInt16(index * 2, sample, true);
  });
  expect(rms(square)).toBe(1000);
});

test('a WAV is a 44-byte header for 16 kHz mono PCM16, then the samples', () => {
  const file = wav(new Uint8Array([1, 2, 3, 4]));
  const view = new DataView(file.buffer);
  expect(new TextDecoder().decode(file.subarray(0, 4))).toBe('RIFF');
  expect(view.getUint32(24, true)).toBe(16_000);
  expect(view.getUint16(22, true)).toBe(1);
  expect(view.getUint32(40, true)).toBe(4);
  expect([...file.subarray(44)]).toEqual([1, 2, 3, 4]);
});
