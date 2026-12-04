import { Result } from 'neverthrow';

/**
 * Reading the computed styles an artifact's editing script reports, for the
 * properties panel, and writing them back as CSS.
 */

/** The number in a CSS length such as `64px`, or undefined for `auto`, `normal`. */
export function pixels(value: string | undefined): number | undefined {
  if (!value) return undefined;
  const number = Number.parseFloat(value);
  return Number.isFinite(number) ? Math.round(number * 100) / 100 : undefined;
}

const HEX = (channel: number) =>
  Math.max(0, Math.min(255, Math.round(channel)))
    .toString(16)
    .padStart(2, '0');

/**
 * A computed colour (`rgb(…)`, `rgba(…)`) as `#rrggbb` or `#rrggbbaa`, or
 * `transparent` when fully transparent. Anything else is returned as it is.
 */
export function colorToHex(value: string | undefined): string | undefined {
  if (!value) return undefined;
  const match =
    /^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:[\s,/]+([\d.]+%?))?\s*\)$/i.exec(
      value.trim()
    );
  if (!match) return value.trim();

  const [, r, g, b, a] = match;
  const alpha =
    a === undefined
      ? 1
      : a.endsWith('%')
        ? Number.parseFloat(a) / 100
        : Number.parseFloat(a);
  if (alpha === 0) return 'transparent';

  const hex = `#${HEX(Number(r))}${HEX(Number(g))}${HEX(Number(b))}`;
  return alpha < 1 ? `${hex}${HEX(alpha * 255)}` : hex;
}

/** The first family a `font-family` list names, without its quotes. */
export function firstFontFamily(value: string | undefined): string | undefined {
  const first = value?.split(',')[0]?.trim();
  return first ? first.replace(/^["']|["']$/g, '') : undefined;
}

const GENERIC_FAMILIES = new Set([
  'serif',
  'sans-serif',
  'monospace',
  'cursive',
  'fantasy',
  'system-ui',
  'ui-serif',
  'ui-sans-serif',
  'ui-monospace',
  'inherit',
  'initial',
]);

/** How a family is written in a `font-family` declaration. */
export const fontFamilyValue = (family: string) =>
  GENERIC_FAMILIES.has(family) ? family : `"${family.replaceAll('"', '')}"`;

const decodeComponent = Result.fromThrowable(decodeURIComponent);

/** A family as a font URL writes it; a malformed escape is kept as written. */
const decodedFamily = (encoded: string) =>
  decodeComponent(encoded).unwrapOr(encoded);

/**
 * The font families a deck's stylesheet loads or names: Google Fonts imports
 * and every `font-family` it declares, in the order they appear.
 */
export function stylesheetFontFamilies(css: string): string[] {
  const families: string[] = [];
  const add = (family: string | undefined) => {
    const name = family?.trim();
    if (name && !GENERIC_FAMILIES.has(name) && !families.includes(name))
      families.push(name);
  };

  for (const [, list] of css.matchAll(/[?&]family=([^&"')\s]+)/g))
    add(decodedFamily(list!.split(':')[0]!.replaceAll('+', ' ')));
  for (const [, value] of css.matchAll(/font-family\s*:\s*([^;}]+)/g))
    add(firstFontFamily(value));

  return families;
}

/** The colours a source writes out, as `#hex`, for a palette to offer. */
export function sourceColors(source: string, limit = 24): string[] {
  const colors: string[] = [];
  for (const [color] of source.matchAll(
    /#(?:[\da-f]{8}|[\da-f]{6}|[\da-f]{3})\b/gi
  )) {
    const value = color.toLowerCase();
    if (!colors.includes(value)) colors.push(value);
    if (colors.length >= limit) break;
  }

  return colors;
}

export const FONT_WEIGHTS = [
  { value: '100', label: 'Thin' },
  { value: '200', label: 'Extra light' },
  { value: '300', label: 'Light' },
  { value: '400', label: 'Regular' },
  { value: '500', label: 'Medium' },
  { value: '600', label: 'Semibold' },
  { value: '700', label: 'Bold' },
  { value: '800', label: 'Extra bold' },
  { value: '900', label: 'Black' },
] as const;

/** The text styles a text element can take, by the tag that gives it. */
export const TEXT_STYLES = [
  { value: 'h1', label: 'Heading 1' },
  { value: 'h2', label: 'Heading 2' },
  { value: 'h3', label: 'Heading 3' },
  { value: 'p', label: 'Body' },
  { value: 'li', label: 'List item' },
  { value: 'blockquote', label: 'Quote' },
  { value: 'small', label: 'Caption' },
  { value: 'code', label: 'Code' },
] as const;

/** A person-facing name for an element, by its tag. */
export function elementLabel(tag: string): string {
  const style = TEXT_STYLES.find((option) => option.value === tag);
  if (style) return style.label;
  if (tag === 'section') return 'Slide';
  if (tag === 'img') return 'Image';
  if (tag === 'a') return 'Link';
  if (tag === 'x-shape') return 'Shape';
  if (tag === 'x-icon') return 'Icon';
  if (tag === 'x-connector') return 'Connector';
  if (tag === 'table') return 'Table';
  if (tag === 'svg') return 'Drawing';
  if (tag === 'ul' || tag === 'ol') return 'List';
  if (tag === 'dc-import') return 'Component';
  if (/^h[4-6]$/.test(tag)) return `Heading ${tag[1]}`;
  if (tag === 'span' || tag === 'strong' || tag === 'em') return 'Text';
  return 'Box';
}

/** How an element's width or height is set, as the properties panel offers it. */
export type SizeMode = 'auto' | 'hug' | 'fill' | 'fixed';

export const SIZE_MODES: readonly { value: SizeMode; label: string }[] = [
  { value: 'auto', label: 'Auto' },
  { value: 'hug', label: 'Hug' },
  { value: 'fill', label: 'Fill' },
  { value: 'fixed', label: 'Fixed' },
];

/** The mode a width or height written in a style attribute stands for. */
export function sizeMode(written: string | undefined): SizeMode {
  const value = written?.trim().toLowerCase();
  if (!value || value === 'auto') return 'auto';
  if (value === 'fit-content' || value === 'max-content') return 'hug';
  if (
    value === '100%' ||
    value === 'stretch' ||
    value === '-webkit-fill-available'
  )
    return 'fill';
  return 'fixed';
}

/** The CSS a size mode writes; a fixed size keeps the element's current one. */
export function sizeValue(mode: SizeMode, current: number | undefined) {
  if (mode === 'auto') return null;
  if (mode === 'hug') return 'fit-content';
  if (mode === 'fill') return '100%';
  return `${Math.round(current ?? 100)}px`;
}

/** One value for four sides, or undefined when they differ. */
export function uniformSides(
  styles: Readonly<Record<string, string>>,
  property: 'padding' | 'margin'
): number | undefined {
  const sides = ['top', 'right', 'bottom', 'left'].map((side) =>
    pixels(styles[`${property}-${side}`])
  );
  return sides.every((side) => side === sides[0]) ? sides[0] : undefined;
}

/** A computed line height as a multiple of the font size. */
export function lineHeightRatio(styles: Readonly<Record<string, string>>) {
  const height = pixels(styles['line-height']);
  const size = pixels(styles['font-size']);
  if (height === undefined || !size) return undefined;
  return Math.round((height / size) * 100) / 100;
}
