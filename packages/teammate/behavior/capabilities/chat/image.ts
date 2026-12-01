/**
 * Fits an attached image for the model with sharp (WebAssembly on the
 * computer): turned upright from its EXIF orientation, no edge over
 * `longEdge` px, and re-encoded as PNG when it has transparency, JPEG
 * otherwise. A phone photo comes out well under every model's size limit.
 * The adapter behind `Shrink`.
 */
import type { Shrink } from './attachment.ts';

/** Past this, models scale an image down themselves: more pixels are tokens spent on nothing. */
export const longEdge = 1568;

export const sharpShrink: Shrink = async (bytes) => {
  // Loaded on first use: sharp's WebAssembly build replaces the global
  // Worker, which only the processes that view an image should pay for.
  const { default: sharp } = await import('sharp');
  // `limitInputPixels` keeps a decompression bomb from taking the process.
  const input = sharp(bytes, {
    limitInputPixels: 100_000_000,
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
