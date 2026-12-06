/**
 * Fonts for laying out a document's text, loaded into every engine worker
 * on demand, the way the Figma editor loads them: this computer's fonts
 * once permitted, else Google Fonts (the files covering the text's
 * scripts). Text read from a file keeps its own glyphs until edited, so
 * fonts load for text the engine lays out (edited or new) and when the type
 * tool or the Character panel is about to change it.
 */

import { localFontsFor } from '@app/features/block-fig/core/fonts';
import { parseStyle } from '@app/features/block-fig/core/type';
import type { AiEngine } from '@core/ai-engine/client';
import type { FontUse } from '@core/ai-engine/types';
import type { GoogleFamily } from '@core/fonts/catalog';
import { createGoogleFonts } from '@core/fonts/loader';
import { createSignal } from 'solid-js';
import type { AiFontSource, AiLocalFont } from '../context/ai-editor-context';

export interface FontLoaderOptions {
  engine: AiEngine;
  source?: AiFontSource;
  /** Called after fonts were registered (text should be drawn again). */
  onRegistered: () => void;
  /** The catalog of Google families (the bundled one by default). */
  catalog?: () => Promise<GoogleFamily[]>;
}

const key = (family: string) => family.trim().toLowerCase();

export function createFontLoader(options: FontLoaderOptions) {
  const { engine, source } = options;
  const google = createGoogleFonts({
    source,
    register: async (bytes, family) =>
      (await engine.registerFont(bytes, family)).length > 0,
    catalog: options.catalog,
    previewPrefix: 'ai-preview',
  });
  const { families, loadCatalog } = google;
  const [documentFonts, setDocumentFonts] = createSignal<FontUse[]>([]);
  /** Families registered from this computer. */
  const local = new Map<string, Promise<boolean>>();
  let localFonts: AiLocalFont[] | null | undefined;

  /** Re-reads the fonts the document's text uses. */
  const refresh = async () => {
    try {
      setDocumentFonts(await engine.fonts());
    } catch {
      // The engine stopped; the list stays as it was.
    }
  };

  /** The fonts on this computer the person already permitted. */
  const permitted = async (): Promise<AiLocalFont[]> => {
    if (localFonts === undefined) {
      try {
        localFonts = (await source?.grantedLocalFonts?.()) ?? null;
      } catch {
        localFonts = null;
      }
    }
    return localFonts ?? [];
  };

  const registerLocal = (family: string, style: string): Promise<boolean> => {
    const k = key(family);
    const known = local.get(k);
    if (known) return known;
    const run = (async () => {
      let any = false;
      for (const font of localFontsFor(await permitted(), family, style)) {
        try {
          any ||=
            (await engine.registerFont(await font.bytes(), family)).length > 0;
        } catch {
          // An unreadable font: the next one may do.
        }
      }
      return any;
    })();
    local.set(k, run);
    return run;
  };

  /**
   * Loads what `family` in `style` needs to lay out `text`. Resolves to
   * whether the family is now available (Inter always is).
   */
  const ensure = async (
    family: string,
    style: string,
    text = ''
  ): Promise<boolean> => {
    if (key(family) === 'inter') return true;
    if (await registerLocal(family, style)) return true;
    return google.ensure(family, parseStyle(style), text);
  };

  /**
   * Loads the fonts of every text the engine lays out; when any arrived,
   * the text is drawn again with them.
   */
  const loadDocumentFonts = async () => {
    await refresh();
    const wanted = documentFonts().filter((f) => f.laidOut);
    const before = google.fileCount() + local.size;
    const loaded = await Promise.all(
      wanted.map((f) => ensure(f.family, f.style))
    );
    if (loaded.some(Boolean) && google.fileCount() + local.size > before)
      options.onRegistered();
  };

  /** Whether `family` can be loaded (Inter, Google, or this computer). */
  const canLoad = (family: string) =>
    key(family) === 'inter' ||
    google.has(family) ||
    (localFonts ?? []).some((f) => key(f.family) === key(family));

  /** The styles a family offers (its Google weights), for the style menu. */
  const stylesOf = (family: string): string[] => {
    const f = families().find((g) => key(g.family) === key(family));
    const weights = google.weightsOf(family);
    if (!f || !weights) return ['Regular', 'Italic', 'Bold', 'Bold Italic'];
    const names: Record<number, string> = {
      100: 'Thin',
      200: 'Extra Light',
      300: 'Light',
      400: 'Regular',
      500: 'Medium',
      600: 'Semi Bold',
      700: 'Bold',
      800: 'Extra Bold',
      900: 'Black',
    };
    const upright = weights.map((w) => names[w] ?? String(w));
    const italic =
      f.italics.length > 0
        ? weights.map((w) => (w === 400 ? 'Italic' : `${names[w] ?? w} Italic`))
        : [];
    return [...upright, ...italic];
  };

  return {
    families,
    documentFonts,
    loadCatalog,
    refresh,
    ensure,
    loadDocumentFonts,
    canLoad,
    preview: google.preview,
    stylesOf,
  };
}

export type FontLoader = ReturnType<typeof createFontLoader>;
