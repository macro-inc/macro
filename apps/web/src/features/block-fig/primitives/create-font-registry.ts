/**
 * The fonts a design's text is laid out in: which ones the document uses
 * and whether each is available, and loading them into every engine
 * worker on demand, from this computer's fonts (once permitted, as Figma's
 * font helper does) or Google Fonts (the files covering the text's
 * scripts). Text keeps Figma's own layout until edited, so fonts load when
 * text is about to be laid out: entering the text editor, changing a font,
 * styling a range.
 */

import type { FigEngine } from '@core/fig-engine/client';
import type { FontUse } from '@core/fig-engine/types';
import type { GoogleFamily } from '@core/fonts/catalog';
import { createGoogleFonts } from '@core/fonts/loader';
import { fireAndForget } from '@core/util/fireAndForget';
import { createSignal } from 'solid-js';
import type {
  FigFontSource,
  LocalFontFile,
} from '../context/fig-viewer-context';
import { localFontsFor } from '../core/fonts';
import { parseStyle } from '../core/type';

export interface FontRegistryOptions {
  engine: FigEngine;
  source?: FigFontSource;
  /** The catalog of Google families (the bundled one by default). */
  catalog?: () => Promise<GoogleFamily[]>;
}

const key = (family: string) => family.trim().toLowerCase();

export function createFontRegistry(options: FontRegistryOptions) {
  const { engine, source } = options;
  const google = createGoogleFonts({
    source,
    register: async (bytes, family) =>
      (await engine.registerFont(bytes, family)).length > 0,
    catalog: options.catalog,
    previewPrefix: 'fig-preview',
  });
  const { families, loadCatalog } = google;
  const [documentFonts, setDocumentFonts] = createSignal<FontUse[]>([]);
  const [localFonts, setLocalFonts] = createSignal<LocalFontFile[] | null>(
    null
  );
  /** Families loaded (or being loaded) from this computer. */
  const fromLocal = new Map<string, Promise<boolean>>();
  /** Re-reads which fonts the document uses and their status. */
  const refresh = async () => {
    try {
      setDocumentFonts(await engine.fonts());
    } catch {
      // The engine stopped; the list stays as it was.
    }
  };

  const registerLocal = (family: string): Promise<boolean> => {
    const k = key(family);
    const known = fromLocal.get(k);
    if (known) return known;
    const fonts = localFontsFor(localFonts() ?? [], family, '');
    if (fonts.length === 0) return Promise.resolve(false);
    const run = (async () => {
      let any = false;
      for (const font of fonts) {
        try {
          const faces = await engine.registerFont(await font.bytes(), family);
          any ||= faces.length > 0;
        } catch {
          // An unreadable font: the next one may do.
        }
      }
      return any;
    })();
    fromLocal.set(k, run);
    return run;
  };

  /**
   * Loads what `family` in `style` needs to lay out `text`: this
   * computer's font when permitted, else Google's files for the text's
   * scripts. Resolves to whether the family is now registered.
   */
  const ensure = async (
    family: string,
    style: string,
    text = ''
  ): Promise<boolean> => {
    if (key(family) === 'inter') return true;
    if (await registerLocal(family)) return true;
    return google.ensure(family, parseStyle(style), text);
  };

  /** Loads every font a text layer's characters use. */
  const ensureAll = async (
    fonts: { family: string; style: string }[],
    text: string
  ) => {
    const results = await Promise.all(
      fonts.map((f) => ensure(f.family, f.style, text))
    );
    if (results.some(Boolean)) await refresh();
  };

  /**
   * Lists this computer's fonts (asking permission: call from a click)
   * and registers the document's families found there.
   */
  const useLocalFonts = async () => {
    if (!source?.localFonts) return;
    setLocalFonts(await source.localFonts());
    fromLocal.clear();
    const used = [...new Set(documentFonts().map((f) => f.family))];
    await Promise.all(used.map((f) => registerLocal(f)));
    await refresh();
  };

  /** Fonts the document uses that neither Google nor this computer has. */
  const missing = () => {
    const google = new Set(families().map((f) => key(f.family)));
    const local = new Set((localFonts() ?? []).map((f) => key(f.family)));
    return documentFonts().filter(
      (f) =>
        f.status === 'MISSING' &&
        !google.has(key(f.family)) &&
        !local.has(key(f.family))
    );
  };

  /** Whether `family` can be loaded (Inter, Google, or this computer). */
  const canLoad = (family: string) =>
    key(family) === 'inter' ||
    google.has(family) ||
    (localFonts() ?? []).some((f) => key(f.family) === key(family));

  // Local fonts already permitted load without asking again.
  const start = async () => {
    await Promise.all([refresh(), loadCatalog()]);
    const granted = await source?.grantedLocalFonts?.();
    if (granted) setLocalFonts(granted);
  };
  fireAndForget(start(), 'fig-fonts');

  return {
    documentFonts,
    /** Google families, once the catalog has loaded. */
    families,
    loadCatalog,
    refresh,
    ensure,
    ensureAll,
    missing,
    canLoad,
    preview: google.preview,
    weightsOf: google.weightsOf,
    /** Whether the browser can list this computer's fonts. */
    canUseLocalFonts: () => Boolean(source?.localFonts),
    localFonts,
    useLocalFonts,
  };
}

export type FontRegistry = ReturnType<typeof createFontRegistry>;
