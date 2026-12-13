/**
 * Playable addresses for a deck's clips, as object URLs revoked with the
 * owner (or when the clip is replaced). A shared presentation's clips are
 * downloaded from where they are stored, never through the engine; an
 * engine opened from a file reads its own. Linked clips play from their
 * https address.
 */

import type { MediaOutline } from '@core/pptx-engine/types';
import { onCleanup } from 'solid-js';
import type { PresentationEngine } from '../context/pptx-editor-context';
import { mimeOf, playableUrl } from '../core/media';

interface ClipUrl {
  /** Which bytes it is for: the part, and the stored bytes' sha256. */
  version: string;
  url: Promise<string | undefined>;
  revoke: () => void;
}

export function createMediaUrls(
  engine: Pick<PresentationEngine, 'asset' | 'assetUrl' | 'mediaBytes'>
) {
  const clips = new Map<string, ClipUrl>();
  onCleanup(() => {
    for (const clip of clips.values()) clip.revoke();
    clips.clear();
  });

  const read = (part: string): Omit<ClipUrl, 'version'> => {
    let revoked = false;
    let release = () => {};
    const url = (async () => {
      const stored = engine.asset?.(part);
      if (stored && engine.assetUrl) {
        const object = await engine.assetUrl(stored);
        release = object.revoke;
        if (revoked) release();
        return object.url;
      }
      const bytes = await engine.mediaBytes?.(part);
      if (!bytes) return undefined;
      const made = URL.createObjectURL(
        new Blob([bytes as Uint8Array<ArrayBuffer>], { type: mimeOf(part) })
      );
      release = () => URL.revokeObjectURL(made);
      if (revoked) release();
      return made;
    })();
    return {
      url,
      revoke: () => {
        revoked = true;
        release();
      },
    };
  };

  /** The address to play `media` from, if it can be played here. */
  const urlOf = (media: MediaOutline): Promise<string | undefined> => {
    if (!media.part) return Promise.resolve(playableUrl(media.url));
    const part = media.part;
    const version = `${part}:${engine.asset?.(part)?.sha256 ?? ''}`;
    const known = clips.get(part);
    if (known?.version === version) return known.url;
    // Replaced by another person: the old clip's URL goes.
    known?.revoke();
    const clip = { version, ...read(part) };
    clip.url = clip.url.catch(() => {
      if (clips.get(part) === clip) clips.delete(part);
      return undefined;
    });
    clips.set(part, clip);
    return clip.url;
  };

  return { urlOf };
}

export type MediaUrls = ReturnType<typeof createMediaUrls>;
