/**
 * Loading Google Fonts into an editor's engine on demand: the catalog, each
 * family's css2 stylesheet (parsed once), and the files a style needs for
 * some text (one per script subset), each fetched and registered once.
 * The design, AI file and presentation editors share it; each adds what
 * its engine needs around it (fonts on this computer, the document's own).
 */

import { createSignal } from 'solid-js';
import {
  type FontFaceSource,
  type FontStyle,
  facesFor,
  type GoogleFamily,
  googleCssUrl,
  googleFamilies,
  parseFontFaces,
} from './catalog';
import type { GoogleFontSource } from './google-source';

export interface GoogleFontsOptions {
  /** Where stylesheets and files come from; without one nothing loads. */
  source?: GoogleFontSource;
  /** Registers a font file (from `url`) with the engine; resolves to whether it took. */
  register: (
    bytes: ArrayBuffer,
    family: string,
    url: string
  ) => Promise<boolean>;
  /** The catalog of Google families (the bundled one by default). */
  catalog?: () => Promise<GoogleFamily[]>;
  /** Names the CSS families previews are drawn in (`<prefix> <family>`). */
  previewPrefix: string;
}

const key = (family: string) => family.trim().toLowerCase();

const WEIGHTS = [100, 200, 300, 400, 500, 600, 700, 800, 900];

/** The style a family's name is previewed in. */
const REGULAR: FontStyle = { weight: 400, italic: false };

export function createGoogleFonts(options: GoogleFontsOptions) {
  const { source, register } = options;
  const catalog = options.catalog ?? googleFamilies;
  const [families, setFamilies] = createSignal<GoogleFamily[]>([]);
  /** Google stylesheets by family, parsed. */
  const stylesheets = new Map<string, Promise<FontFaceSource[]>>();
  /** Font files fetched and registered (or on their way). */
  const files = new Map<string, Promise<boolean>>();
  const previews = new Map<string, Promise<string | undefined>>();
  let catalogLoad: Promise<GoogleFamily[]> | undefined;

  const loadCatalog = () => {
    catalogLoad ??= (async () => {
      try {
        const list = await catalog();
        setFamilies(list);
        return list;
      } catch {
        return [];
      }
    })();
    return catalogLoad;
  };

  /** The catalog entry for `family`, when Google has it. */
  const family = async (name: string) =>
    (await loadCatalog()).find((f) => key(f.family) === key(name));

  const registerFile = (name: string, url: string): Promise<boolean> => {
    const known = files.get(url);
    if (known) return known;
    const run = (async () => {
      if (!source) return false;
      try {
        return await register(await source.file(url), name, url);
      } catch {
        files.delete(url);
        return false;
      }
    })();
    files.set(url, run);
    return run;
  };

  const facesOf = (f: GoogleFamily): Promise<FontFaceSource[]> => {
    const k = key(f.family);
    let faces = stylesheets.get(k);
    if (!faces) {
      const load = async (): Promise<FontFaceSource[]> => {
        if (!source) return [];
        try {
          return parseFontFaces(await source.stylesheet(googleCssUrl(f)));
        } catch {
          // Offline: asked again next time.
          stylesheets.delete(k);
          return [];
        }
      };
      faces = load();
      stylesheets.set(k, faces);
    }
    return faces;
  };

  /**
   * Loads Google's files for `name` in `style` that `text` needs (its
   * scripts, Latin always). Resolves to whether the family is registered;
   * false when Google doesn't have it.
   */
  const ensure = async (
    name: string,
    style: FontStyle,
    text = ''
  ): Promise<boolean> => {
    const google = await family(name);
    if (!google || !source) return false;
    const faces = facesFor(
      (await facesOf(google)).map((f) => ({ ...f, family: google.family })),
      style,
      text
    );
    const loaded = await Promise.all(
      faces.map((f) => registerFile(name, f.url))
    );
    return loaded.some(Boolean);
  };

  /**
   * A CSS family that draws `name` in its own face, for a picker: Google's
   * few-glyph file for `text` (the name itself by default), or the
   * installed font.
   */
  const preview = (
    name: string,
    text?: string
  ): Promise<string | undefined> => {
    const k = `${key(name)}\u0000${text ?? ''}`;
    let known = previews.get(k);
    if (!known) {
      const load = async (): Promise<string | undefined> => {
        try {
          const google = await family(name);
          if (!google || !source)
            return document.fonts.check(`12px "${name}"`) ? name : undefined;
          const glyphs = text ?? google.family;
          const css = await source.stylesheet(googleCssUrl(google, glyphs));
          // The upright regular: Google may list a family's italics first.
          const faces = parseFontFaces(css);
          const face = facesFor(faces, REGULAR, glyphs)[0] ?? faces[0];
          if (!face) return undefined;
          // One CSS family per glyph set: two subsets under one name would
          // compete for the same characters.
          const cssName =
            text === undefined
              ? `${options.previewPrefix} ${google.family}`
              : `${options.previewPrefix} ${google.family} ${text}`;
          const font = new FontFace(cssName, `url(${face.url})`);
          await font.load();
          document.fonts.add(font);
          return cssName;
        } catch {
          return undefined;
        }
      };
      known = load();
      previews.set(k, known);
    }
    return known;
  };

  /** Weights a family offers, when it is a Google family. */
  const weightsOf = (name: string): number[] | undefined => {
    const f = families().find((g) => key(g.family) === key(name));
    if (!f) return undefined;
    const axis = f.axes.find(([tag]) => tag === 'wght');
    if (!axis) return f.weights;
    return WEIGHTS.filter((w) => w >= axis[1] && w <= axis[2]);
  };

  /** Whether Google has `name` (once the catalog has loaded). */
  const has = (name: string) =>
    families().some((f) => key(f.family) === key(name));

  return {
    /** Google families, once the catalog has loaded. */
    families,
    loadCatalog,
    family,
    has,
    ensure,
    preview,
    weightsOf,
    /** How many files were asked for, to tell whether a load added any. */
    fileCount: () => files.size,
  };
}

export type GoogleFonts = ReturnType<typeof createGoogleFonts>;
