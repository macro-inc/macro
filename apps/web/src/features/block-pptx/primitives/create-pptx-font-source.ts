/**
 * The font picker's source over the engine's fonts and the Google Fonts
 * catalog (the loader the design and AI editors share).
 *
 * The deck's families come from the engine, with how each is drawn (its
 * own font, one the deck embeds, a metric-compatible substitute, or a
 * fallback). Families Google has are loaded the first time the deck uses
 * them or someone picks one; for a family Google lacks (Georgia, Arial),
 * the engine's catalog substitute (Gelasio, Arimo) is loaded instead.
 */

import type { GoogleFamily } from '@core/fonts/catalog';
import type { GoogleFontSource } from '@core/fonts/google-source';
import { createGoogleFonts } from '@core/fonts/loader';
import type { FontResolution } from '@core/pptx-engine/types';
import { Telemetry } from '@macro-inc/observability';
import { type Accessor, createSignal } from 'solid-js';
import { match } from 'ts-pattern';
import type { PresentationFonts } from '../context/pptx-editor-context';
import { scriptFamilies } from '../core/font-scripts';
import {
  COMMON_FONTS,
  type FontEntry,
  type PptxFontSource,
} from '../core/font-source';

export interface PptxFontSourceOptions {
  /** The engine's fonts; without them only the common fonts are listed. */
  fonts?: PresentationFonts;
  /** Where Google Fonts come from; without it nothing is downloaded. */
  google?: GoogleFontSource;
  /** Fonts picked recently, most recent first. */
  recentFamilies: Accessor<string[]>;
  /** Called after fonts were added (slides should be drawn again). */
  onFontsAdded: () => Promise<void>;
  /** The catalog of Google families (the bundled one by default). */
  catalog?: () => Promise<GoogleFamily[]>;
  /**
   * Adds a font (its bytes) to the page under a CSS family name; resolves
   * to whether it loaded. The document's font set by default.
   */
  loadFace?: (cssName: string, bytes: Uint8Array) => Promise<boolean>;
}

/**
 * Font sources made so far: each names its embedded previews apart, since
 * two open decks can embed different faces under one family name.
 */
let sourceCount = 0;

/** Waits for `run` without its failure, which its caller handles. */
async function settled(run: Promise<unknown>): Promise<void> {
  try {
    await run;
  } catch {
    // Handled where `run` is awaited.
  }
}

/** Adds a font to the document's font set. */
async function addToDocument(
  cssName: string,
  bytes: Uint8Array
): Promise<boolean> {
  if (typeof FontFace === 'undefined') return false;
  // A copy backed by a plain ArrayBuffer, as FontFace takes.
  const face = new FontFace(cssName, bytes.slice());
  await face.load();
  document.fonts.add(face);
  return true;
}

/** The styles loaded for a family: regular, bold, italic, bold italic. */
const STYLES = [
  { weight: 400, italic: false },
  { weight: 700, italic: false },
  { weight: 400, italic: true },
  { weight: 700, italic: true },
];

const key = (family: string) => family.trim().toLowerCase();

/**
 * Google families that look like the engine's bundled faces, for previews:
 * the Liberation faces are metric-compatible with these.
 */
const PREVIEW_STAND_INS: Record<string, string> = {
  'liberation sans': 'Arimo',
  'liberation sans narrow': 'Arimo',
  'liberation serif': 'Tinos',
  'liberation mono': 'Cousine',
};

export interface PptxFontSourceControls extends PptxFontSource {
  /** Loads the fonts the deck names that Google (or a substitute) has. */
  loadDeckFonts: () => Promise<void>;
}

export function createPptxFontSource(
  options: PptxFontSourceOptions
): PptxFontSourceControls {
  const { fonts } = options;
  const canDownload = Boolean(fonts && options.google);
  const loadFace = options.loadFace ?? addToDocument;
  const google = createGoogleFonts({
    source: fonts ? options.google : undefined,
    register: async (bytes, _family, url) =>
      fonts ? (await fonts.register(bytes, url)) > 0 : false,
    catalog: options.catalog,
    previewPrefix: 'pptx-preview',
  });
  const [deckFamilies, setDeckFamilies] = createSignal<string[]>([]);
  /** Every character the deck's text uses: which script subsets to fetch. */
  const [deckText, setDeckText] = createSignal('');
  const [resolutions, setResolutions] = createSignal<
    Record<string, FontResolution>
  >({});
  const [loading, setLoading] = createSignal<string[]>([]);

  /** Re-reads the deck's families and how they, and the listed ones, draw. */
  /** The deck's latest font resolution, settled either way. */
  let resolving: Promise<void> = Promise.resolve();
  const refresh = () => {
    const run = resolveDeck();
    resolving = settled(run);
    return run;
  };
  const resolveDeck = async () => {
    if (!fonts) return;
    const [families, text] = await Promise.all([
      fonts.families(),
      fonts.characters(),
    ]);
    setDeckText(text);
    const asked = [
      ...new Set([...families, ...options.recentFamilies(), ...COMMON_FONTS]),
    ];
    const resolved = await fonts.resolve(asked);
    const byKey: Record<string, FontResolution> = {};
    for (const r of resolved) byKey[key(r.family)] = r;
    setDeckFamilies(families);
    setResolutions(byKey);
  };

  /**
   * Loads `family` from Google, else the first of the engine's substitutes
   * for it that Google has. Resolves to whether any file was registered.
   */
  const load = async (family: string): Promise<boolean> => {
    if (!fonts) return false;
    await google.loadCatalog();
    let target = google.has(family) ? family : undefined;
    if (!target) {
      // Only substitutes better than the one already drawn (Calibri is
      // already drawn with Carlito; Georgia with Liberation Serif is not
      // yet with Gelasio).
      const substitutes = await fonts.substitutes(family);
      const resolution = resolutions()[key(family)];
      const drawn =
        resolution?.kind === 'substitute'
          ? substitutes.findIndex((s) => key(s) === key(resolution.drawnWith))
          : -1;
      const better = drawn >= 0 ? substitutes.slice(0, drawn) : substitutes;
      target = better.find((s) => google.has(s));
    }
    if (!target) return false;
    const before = google.fileCount();
    const name = target;
    // The subsets the deck's text needs (Latin always), not only Latin.
    const text = deckText();
    const loaded = await Promise.all(
      STYLES.map((style) => google.ensure(name, style, text))
    );
    return loaded.some(Boolean) && google.fileCount() > before;
  };

  const drawnAsIs = (family: string) => {
    const kind = resolutions()[key(family)]?.kind;
    return kind === 'exact' || kind === 'embedded';
  };

  /** Loads what `families` need, then draws the slides again once. */
  const loadAll = (families: string[], reason: string) =>
    Telemetry.span('pptx.fonts.load', async (span) => {
      span.setAttr('fonts.reason', reason);
      span.setAttr('fonts.requested', families.length);
      const wanted = families.filter((f) => !drawnAsIs(f));
      span.setAttr('fonts.wanted', wanted.length);
      if (wanted.length === 0) return;
      setLoading((list) => [...new Set([...list, ...wanted])]);
      try {
        const results = await Promise.all(wanted.map((f) => load(f)));
        const added = results.filter(Boolean).length;
        span.setAttr('fonts.added', added);
        if (added > 0) {
          await refresh();
          await options.onFontsAdded();
        }
      } finally {
        setLoading((list) => list.filter((f) => !wanted.includes(f)));
      }
    });

  /** Embedded fonts' preview CSS families, by family (loaded once). */
  const embeddedPreviews = new Map<string, Promise<string | undefined>>();
  const embeddedPrefix = `pptx-embedded ${++sourceCount}`;
  const embeddedPreview = (family: string): Promise<string | undefined> => {
    const k = key(family);
    let known = embeddedPreviews.get(k);
    if (!known) {
      const load = async () => {
        if (!fonts) return undefined;
        try {
          const bytes = await fonts.embeddedData(family);
          if (!bytes) return undefined;
          const cssName = `${embeddedPrefix} ${family}`;
          return (await loadFace(cssName, bytes)) ? cssName : undefined;
        } catch {
          return undefined;
        }
      };
      known = load();
      embeddedPreviews.set(k, known);
    }
    return known;
  };

  const entry = (family: string): FontEntry => {
    const category = google
      .families()
      .find((g) => key(g.family) === key(family))?.category;
    if (loading().some((f) => key(f) === key(family)))
      return { family, category, status: 'loading' };
    const resolution = resolutions()[key(family)];
    if (!resolution) return { family, category, status: 'available' };
    return match(resolution)
      .with({ kind: 'exact' }, () => ({
        family,
        category,
        status: 'available' as const,
      }))
      .with({ kind: 'embedded' }, () => ({
        family,
        category,
        status: 'embedded' as const,
      }))
      .with({ kind: 'substitute' }, ({ drawnWith }) => ({
        family,
        category,
        status: 'substituted' as const,
        substitute: drawnWith,
      }))
      .with({ kind: 'fallback' }, ({ drawnWith }) =>
        // A family Google has loads when picked.
        canDownload && google.has(family)
          ? { family, category, status: 'available' as const }
          : {
              family,
              category,
              status: 'substituted' as const,
              substitute: drawnWith,
            }
      )
      .exhaustive();
  };

  return {
    inDeck: () => () => deckFamilies().map(entry),
    recent: () => () => options.recentFamilies().map(entry),
    search: (query) => {
      const q = query.trim().toLowerCase();
      const seen = new Set<string>();
      const results: FontEntry[] = [];
      const add = (family: string) => {
        const k = key(family);
        if (seen.has(k) || !k.includes(q)) return;
        seen.add(k);
        results.push(entry(family));
      };
      for (const family of COMMON_FONTS) add(family);
      // Google's families only where they can be downloaded.
      if (canDownload)
        for (const family of google.families()) add(family.family);
      return results;
    },
    ensure: async (family) => {
      try {
        await loadAll([family], 'pick');
      } catch {
        // Offline or refused: the engine draws its substitute.
      }
    },
    preview: async (family) => {
      // Decided once the deck's fonts resolve: a font the deck embeds is
      // shown in its own bytes, from the engine (Google's same-named family
      // would show a face the deck doesn't use).
      await resolving;
      if (entry(family).status === 'embedded') return embeddedPreview(family);
      if (!canDownload) return undefined;
      await google.loadCatalog();
      // The face the deck draws it with: its own, or the substitute's.
      const shown = entry(family);
      const face = shown.substitute ?? family;
      const target = PREVIEW_STAND_INS[key(face)] ?? face;
      return google.has(target) ? google.preview(target, family) : undefined;
    },
    loadDeckFonts: async () => {
      try {
        await Promise.all([
          refresh(),
          canDownload ? google.loadCatalog() : undefined,
        ]);
        // Plus fonts for scripts the named families and the bundled faces
        // lack (Japanese, Thai...), which the engine falls back to.
        await loadAll(
          [...deckFamilies(), ...scriptFamilies(deckText())],
          'deck'
        );
      } catch {
        // The engine stopped or the network failed: substitutes stay.
      }
    },
  };
}
