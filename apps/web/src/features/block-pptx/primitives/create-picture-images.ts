/**
 * The original images of pictures, for crop mode and the adjustment
 * galleries' previews. For shared presentations, reads from `opcAssets` via
 * `engine.assetUrl` (`createOfficeAssetObjectUrl`) when available; otherwise
 * decodes the hydrated image part carried by `copyShapes`. Each image is
 * decoded once and its object URL is revoked on eviction or cleanup.
 */

import { fireAndForget } from '@core/util/fireAndForget';
import { resolveSafeAssetBlobType } from '@queries/storage/office-runtime';
import { onCleanup } from 'solid-js';
import type { PresentationEngine } from '../context/pptx-editor-context';
import { pictureImagePart, pictureImageTarget } from '../core/picture';
import type { PresentationSession } from './create-presentation-session';

export interface PictureImage {
  /** The decoded original image (crop and adjustments not applied). */
  image: HTMLImageElement;
  /** An object URL of it. */
  url: string;
}

export interface PictureImages {
  /**
   * The original image of a picture on the current slide; `null` when it
   * can't be read or the browser can't draw its format (EMF, TIFF...).
   */
  load: (shape: number) => Promise<PictureImage | null>;
}

interface DecodedEntry {
  image: HTMLImageElement;
  url: string;
  revoke: () => void;
}

/** Decoded images kept, oldest dropped first. */
const KEEP = 8;

async function decodeUrl(
  url: string,
  revoke: () => void
): Promise<DecodedEntry | null> {
  const image = new Image();
  image.src = url;
  try {
    await image.decode();
  } catch {
    revoke();
    return null;
  }
  return { image, url, revoke };
}

async function decodePart(part: {
  contentType: string;
  data: string;
}): Promise<DecodedEntry | null> {
  try {
    const binary = atob(part.data);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
    const safeType = resolveSafeAssetBlobType(part.contentType, bytes);
    const url = URL.createObjectURL(new Blob([bytes], { type: safeType }));
    return decodeUrl(url, () => URL.revokeObjectURL(url));
  } catch {
    return null;
  }
}

async function release(entry: Promise<DecodedEntry | null>) {
  const old = await entry;
  old?.revoke();
}

export function createPictureImages(options: {
  engine: PresentationEngine;
  session: PresentationSession;
}): PictureImages {
  const { engine, session } = options;
  const decoded = new Map<string, Promise<DecodedEntry | null>>();
  let disposed = false;

  onCleanup(() => {
    disposed = true;
    for (const entry of decoded.values()) {
      fireAndForget(release(entry), 'pptx-editor');
    }
    decoded.clear();
  });

  const cache = (
    key: string,
    make: () => Promise<DecodedEntry | null>
  ): Promise<PictureImage | null> => {
    let entry = decoded.get(key);
    if (!entry) {
      entry = make().then((made) => {
        if (disposed) {
          made?.revoke();
          return null;
        }
        if (made === null && decoded.get(key) === entry) {
          decoded.delete(key);
        }
        return made;
      });
      decoded.set(key, entry);
      if (decoded.size > KEEP) {
        const [oldest, value] = decoded.entries().next().value as [
          string,
          Promise<DecodedEntry | null>,
        ];
        decoded.delete(oldest);
        fireAndForget(release(value), 'pptx-editor');
      }
    }
    return entry.then((made) =>
      made ? { image: made.image, url: made.url } : null
    );
  };

  const load = async (shape: number) => {
    let payload: string;
    try {
      payload = await engine.copyShapes(session.slideIndex(), [shape]);
    } catch {
      return null;
    }

    const target = pictureImageTarget(payload);
    const descriptor = target ? engine.asset?.(target) : undefined;
    if (descriptor && engine.assetUrl) {
      const fetchUrl = engine.assetUrl;
      return cache(`asset:${descriptor.sha256}`, async () => {
        try {
          const object = await fetchUrl(descriptor);
          return decodeUrl(object.url, object.revoke);
        } catch {
          return null;
        }
      });
    }

    const part = pictureImagePart(payload);
    if (!part) return null;
    // Same bytes, same image: a cheap fingerprint of the base64.
    const key = `${part.contentType}:${part.data.length}:${part.data.slice(0, 96)}:${part.data.slice(-96)}`;
    return cache(key, () => decodePart(part));
  };

  return { load };
}
