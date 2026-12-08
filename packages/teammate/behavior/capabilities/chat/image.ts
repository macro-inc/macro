/**
 * Fits an attached image for the model with sharp (WebAssembly on the
 * computer): turned upright from its EXIF orientation, no edge over
 * `longEdge` px, and re-encoded as PNG when it has transparency, JPEG
 * otherwise. A phone photo comes out well under every model's size limit.
 * The adapter behind `Shrink`.
 */
import type { Shrink } from './attachment.ts';

/**
 * How long fitting one image may take. sharp's WebAssembly build runs on
 * worker threads; one that wedges would otherwise hold the script until its
 * own 10-minute timeout, with nothing said and no span exported.
 */
export const shrinkTimeoutMs = 30_000;

export class ImageFitTimeoutError extends Error {
  readonly code = 'IMAGE_FIT_TIMEOUT';

  constructor(ms: number) {
    super(`the image took over ${ms / 1000}s to fit`);
  }
}

/** `shrink`, refused once it has taken `ms`: a hung fit is an image that can't be viewed, not a silent script. */
export const bounded =
  (shrink: Shrink, ms = shrinkTimeoutMs): Shrink =>
  (bytes) =>
    new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new ImageFitTimeoutError(ms)), ms);
      shrink(bytes).then(
        (shrunk) => {
          clearTimeout(timer);
          resolve(shrunk);
        },
        (error: unknown) => {
          clearTimeout(timer);
          reject(error);
        }
      );
    });

/** Past this, models scale an image down themselves: more pixels are tokens spent on nothing. */
export const longEdge = 1568;

export const sharpShrink: Shrink = async (bytes) => {
  // Loaded on first use: sharp's WebAssembly build replaces the global
  // Worker, which only the processes that view an image should pay for.
  const { default: sharp } = await import('sharp');
  // `limitInputPixels` keeps a decompression bomb from taking the process.
  const input = sharp(bytes, {
    limitInputPixels: 40_000_000,
    animated: false,
  });
  const { width = 0, height = 0, hasAlpha } = await input.metadata();
  const resized = Math.max(width, height) > longEdge;
  const upright = input.rotate().resize({
    width: longEdge,
    height: longEdge,
    fit: 'inside',
    withoutEnlargement: true,
  });
  return hasAlpha
    ? {
        bytes: await upright.png().toBuffer(),
        mimeType: 'image/png',
        resized,
      }
    : {
        bytes: await upright.jpeg({ quality: 85 }).toBuffer(),
        mimeType: 'image/jpeg',
        resized,
      };
};
