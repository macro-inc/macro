/**
 * The notes of a design canvas (`canvas.json`'s `notes`) as a canvas shows
 * them: titles, set in bold, and sticky notes, which wrap at their width.
 * Sizes and colours are the ones a design canvas draws them in.
 */

export type ImportedNote =
  | {
      kind: 'title';
      text: string;
      x: number;
      y: number;
      fontSize: number;
      /** The widest the title runs; a longer one is set smaller to fit. */
      maxWidth: number | undefined;
      italic: boolean;
      /** Undefined for the canvas's own ink, which follows its theme. */
      color: string | undefined;
    }
  | {
      kind: 'sticky';
      text: string;
      x: number;
      y: number;
      width: number;
      fontSize: number;
      bold: boolean;
      italic: boolean;
      fill: string;
      color: string;
    };

/** The named sizes of a note's type, in pixels. */
export const NOTE_SIZES: Readonly<Record<string, number>> = {
  s: 14,
  m: 24,
  l: 40,
  xl: 72,
  xxl: 120,
};

/** A title's colours; one without a colour takes the canvas's ink. */
export const TITLE_COLORS: Readonly<Record<string, string>> = {
  gray: '#73726C',
  red: '#C62828',
  orange: '#A05C00',
  green: '#2E7D32',
  teal: '#3F7566',
  blue: '#2A78D6',
  purple: '#6A64A8',
  pink: '#AD4D72',
};

/** A sticky note's paper; the yellow is the one it has by default. */
export const STICKY_FILLS: Readonly<Record<string, string>> = {
  yellow: '#FEF3A2',
  gray: '#D9D6D0',
  red: '#F5C6C2',
  orange: '#F8D9B8',
  green: '#CFE5C9',
  teal: '#C4E4E0',
  blue: '#C8DAF4',
  purple: '#DCCDF1',
  pink: '#F4CADF',
};

/** A sticky note's text, the same on every paper. */
export const STICKY_INK = '#4A4220';

const TITLE_SIZE = NOTE_SIZES.xl!;
const STICKY_SIZE = NOTE_SIZES.s!;
const STICKY_WIDTH = 240;

const record = (value: unknown): Record<string, unknown> | undefined =>
  value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
const number = (value: unknown) =>
  typeof value === 'number' && Number.isFinite(value) ? value : undefined;
const positive = (value: unknown) => {
  const found = number(value);
  return found !== undefined && found > 0 ? found : undefined;
};

/** A note's size: a named one, or pixels within what a canvas sets text in. */
function fontSize(value: unknown, fallback: number) {
  if (typeof value === 'string')
    return Object.hasOwn(NOTE_SIZES, value) ? NOTE_SIZES[value]! : fallback;
  const pixels = positive(value);
  return pixels === undefined ? fallback : Math.min(pixels, 1000);
}

const pick = (colors: Readonly<Record<string, string>>, value: unknown) =>
  typeof value === 'string' && Object.hasOwn(colors, value)
    ? colors[value]
    : undefined;

/**
 * The titles and sticky notes among a canvas's notes. The rest (shapes,
 * lines and drawings people added by hand) are left out.
 */
export function readDesignNotes(notes: unknown): ImportedNote[] {
  return Object.values(record(notes) ?? {}).flatMap((value): ImportedNote[] => {
    const note = record(value);
    const text = typeof note?.text === 'string' ? note.text : '';
    if (!note || !text.trim()) return [];

    const x = number(note.x) ?? 0;
    const y = number(note.y) ?? 0;
    const italic = note.italic === true;
    const kind = typeof note.kind === 'string' ? note.kind : undefined;
    if (kind?.startsWith('title'))
      return [
        {
          kind: 'title',
          text,
          x,
          y,
          fontSize: fontSize(note.size, TITLE_SIZE),
          maxWidth: positive(note.maxW),
          italic,
          color: pick(TITLE_COLORS, note.color),
        },
      ];
    if (kind !== undefined) return [];

    return [
      {
        kind: 'sticky',
        text,
        x,
        y,
        width: positive(note.w) ?? STICKY_WIDTH,
        fontSize: fontSize(note.size, STICKY_SIZE),
        bold: note.bold === true,
        italic,
        fill: pick(STICKY_FILLS, note.fill) ?? STICKY_FILLS.yellow!,
        color: STICKY_INK,
      },
    ];
  });
}
