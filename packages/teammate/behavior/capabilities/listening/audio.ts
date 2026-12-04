/**
 * Pure pieces of a listening session's audio: cutting the one continuous
 * capture into overlapping windows, telling silence from sound, and the WAV
 * header a window or a recording is sent and kept with.
 */
import { audio } from './config.ts';

/**
 * Cuts a continuous PCM stream into windows of `windowBytes`, one every
 * `stepBytes` of new audio, each overlapping the one before by the
 * difference. Nothing is recorded twice: the windows are views of the same
 * stream. Each window returned is its own copy.
 */
export const windower = (windowBytes: number, stepBytes: number) => {
  if (stepBytes <= 0 || stepBytes > windowBytes)
    throw new Error('a step is more than nothing and at most a window');
  const kept = new Uint8Array(windowBytes);
  let filled = 0;
  // New bytes since the last window was cut.
  let since = 0;
  let cutOnce = false;

  return (chunk: Uint8Array): readonly Uint8Array[] => {
    const cut: Uint8Array[] = [];
    let at = 0;
    while (at < chunk.length) {
      // Take only up to the next window boundary, so each window ends where it should.
      const untilWindow = cutOnce ? stepBytes - since : windowBytes - filled;
      const take = Math.min(untilWindow, chunk.length - at);
      const part = chunk.subarray(at, at + take);
      if (filled + take <= windowBytes) {
        kept.set(part, filled);
        filled += take;
      } else {
        // Full: slide the window left by what comes in.
        kept.copyWithin(0, take);
        kept.set(part, windowBytes - take);
      }
      since += take;
      at += take;
      const due = cutOnce ? since >= stepBytes : filled >= windowBytes;
      if (due) {
        cut.push(kept.slice());
        since = 0;
        cutOnce = true;
      }
    }
    return cut;
  };
};

/** The root mean square of PCM16 little-endian samples. */
export const rms = (pcm: Uint8Array): number => {
  const samples = new DataView(pcm.buffer, pcm.byteOffset, pcm.byteLength);
  const count = Math.floor(pcm.byteLength / 2);
  if (count === 0) return 0;
  let sum = 0;
  for (let index = 0; index < count; index += 1) {
    const sample = samples.getInt16(index * 2, true);
    sum += sample * sample;
  }
  return Math.sqrt(sum / count);
};

/** A 44-byte WAV header for `dataBytes` of the session's PCM16. */
export const wavHeader = (dataBytes: number): Uint8Array => {
  const header = new Uint8Array(44);
  const view = new DataView(header.buffer);
  const text = (at: number, value: string) => {
    for (let index = 0; index < value.length; index += 1)
      view.setUint8(at + index, value.charCodeAt(index));
  };
  const blockAlign = audio.channels * audio.bytesPerSample;
  text(0, 'RIFF');
  view.setUint32(4, 36 + dataBytes, true);
  text(8, 'WAVE');
  text(12, 'fmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, audio.channels, true);
  view.setUint32(24, audio.rate, true);
  view.setUint32(28, audio.rate * blockAlign, true);
  view.setUint16(32, blockAlign, true);
  view.setUint16(34, audio.bytesPerSample * 8, true);
  text(36, 'data');
  view.setUint32(40, dataBytes, true);
  return header;
};

/** PCM as a WAV file. */
export const wav = (pcm: Uint8Array): Uint8Array => {
  const file = new Uint8Array(44 + pcm.byteLength);
  file.set(wavHeader(pcm.byteLength), 0);
  file.set(pcm, 44);
  return file;
};
