/**
 * Where the font picker's list comes from, and how it is laid out.
 *
 * `PptxFontSource` is the contract `createPptxFontSource` implements over
 * the engine's fonts (the deck's embedded fonts included) and the shared
 * Google Fonts catalog. Theme fonts are not the source's: they come from the
 * deck's outline.
 */

import type { Accessor } from 'solid-js';

export type FontStatus =
  | 'available'
  | 'embedded'
  | 'substituted'
  | 'loading'
  | 'unavailable';

export type FontCategory =
  | 'sans-serif'
  | 'serif'
  | 'display'
  | 'handwriting'
  | 'monospace';

export interface FontEntry {
  family: string;
  category?: FontCategory;
  status: FontStatus;
  /** The face drawn instead, when `status` is 'substituted'. */
  substitute?: string;
}

export interface PptxFontSource {
  /** Fonts the deck uses. */
  inDeck(): Accessor<FontEntry[]>;
  /** Fonts picked recently, most recent first. */
  recent(): Accessor<FontEntry[]>;
  /**
   * Fonts matching `query`; the empty query lists every font to browse. The
   * picker calls it while it is open; read signals in it to update the list.
   */
  search(query: string): FontEntry[];
  /** Resolves once `family` can be measured and drawn. */
  ensure(family: string): Promise<void>;
  /**
   * A CSS family that draws `family`'s name as the deck would (in its own
   * face, or the one drawn instead), loaded on demand; absent, or resolving
   * to undefined, when there is none to show.
   */
  preview?(family: string): Promise<string | undefined>;
}

/** Fonts every deck can use; the engine substitutes metric-compatible faces. */
export const COMMON_FONTS = [
  'Arial',
  'Arial Black',
  'Arial Narrow',
  'Book Antiqua',
  'Calibri',
  'Calibri Light',
  'Cambria',
  'Candara',
  'Century Gothic',
  'Consolas',
  'Constantia',
  'Corbel',
  'Courier New',
  'Franklin Gothic Book',
  'Garamond',
  'Georgia',
  'Gill Sans MT',
  'Helvetica',
  'Lucida Console',
  'Palatino Linotype',
  'Segoe UI',
  'Tahoma',
  'Times New Roman',
  'Trebuchet MS',
  'Verdana',
];

/** Theme font references in DrawingML: the heading and body fonts. */
export const THEME_HEADING_FONT = '+mj-lt';
export const THEME_BODY_FONT = '+mn-lt';

export type FontSectionId = 'theme' | 'deck' | 'recent' | 'all';

/** One row of the picker. Keys are unique; a font can be in several sections. */
export interface FontOption {
  key: string;
  /** What picking it applies: a family, or a theme font reference. */
  value: string;
  /** The family it shows, and draws its row in. */
  family: string;
  /** "Headings" or "Body" beside a theme font. */
  role?: string;
  status: FontStatus;
  substitute?: string;
}

export interface FontSection {
  id: FontSectionId;
  options: FontOption[];
}

function matches(family: string, query: string): boolean {
  return family.toLowerCase().includes(query.trim().toLowerCase());
}

function option(section: FontSectionId, entry: FontEntry): FontOption {
  return {
    key: `${section}:${entry.family}`,
    value: entry.family,
    family: entry.family,
    status: entry.status,
    substitute: entry.substitute,
  };
}

/**
 * The picker's sections for a query: Theme fonts, In this deck, Recently
 * used, then All fonts (the source's search). Empty sections are left out.
 * The font in use stays listed under All fonts even when the source doesn't
 * know it, so the current value always resolves to a row.
 */
export function fontSections(input: {
  query: string;
  theme?: { major: string; minor: string };
  inDeck: FontEntry[];
  recent: FontEntry[];
  results: FontEntry[];
  /** The font of the selection (a family or a theme reference). */
  current?: string;
}): FontSection[] {
  const { query } = input;
  const theme: FontOption[] = input.theme
    ? [
        {
          key: 'theme:heading',
          value: THEME_HEADING_FONT,
          family: input.theme.major,
          role: 'Headings',
          status: 'available' as const,
        },
        {
          key: 'theme:body',
          value: THEME_BODY_FONT,
          family: input.theme.minor,
          role: 'Body',
          status: 'available' as const,
        },
      ].filter((o) => matches(o.family, query))
    : [];
  const all = input.results.map((entry) => option('all', entry));
  const current = input.current;
  if (
    current &&
    !current.startsWith('+') &&
    matches(current, query) &&
    !all.some((o) => o.family === current)
  )
    all.unshift(option('all', { family: current, status: 'available' }));
  const sections: FontSection[] = [
    { id: 'theme', options: theme },
    {
      id: 'deck',
      options: input.inDeck
        .filter((e) => matches(e.family, query))
        .map((e) => option('deck', e)),
    },
    {
      id: 'recent',
      options: input.recent
        .filter((e) => matches(e.family, query))
        .map((e) => option('recent', e)),
    },
    { id: 'all', options: all },
  ];
  return sections.filter((section) => section.options.length > 0);
}

/**
 * The key of the row that shows the selection's font, its first listing,
 * without building the list: a theme row, then In this deck, Recently used,
 * All fonts. A mixed selection (no font) gets a key no row has.
 */
export function currentKey(input: {
  value: string | undefined;
  inDeck: FontEntry[];
  recent: FontEntry[];
}): string {
  const { value } = input;
  if (!value) return 'none';
  if (value === THEME_HEADING_FONT) return 'theme:heading';
  if (value === THEME_BODY_FONT) return 'theme:body';
  if (input.inDeck.some((e) => e.family === value)) return `deck:${value}`;
  if (input.recent.some((e) => e.family === value)) return `recent:${value}`;
  return `all:${value}`;
}
