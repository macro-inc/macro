/**
 * Named text and highlight colors. A text node stores a color as a CSS
 * declaration on a theme variable (`color: var(--md-text-red)`), never a
 * literal color, so each theme decides how a token looks. Highlight is the
 * `highlight` text format: Yellow is the format alone, other colors add a
 * `background-color` declaration on their variable.
 */
export const TEXT_COLOR_TOKENS = [
  'gray',
  'red',
  'yellow',
  'green',
  'blue',
  'purple',
] as const;
export type TextColorToken = (typeof TEXT_COLOR_TOKENS)[number];

export const HIGHLIGHT_COLOR_TOKENS = [
  'yellow',
  'green',
  'blue',
  'pink',
  'purple',
] as const;
export type HighlightColorToken = (typeof HIGHLIGHT_COLOR_TOKENS)[number];

/** The highlight a bare `highlight` format (no background style) shows. */
export const DEFAULT_HIGHLIGHT_COLOR: HighlightColorToken = 'yellow';

export const TEXT_COLOR_PROPERTY = 'color';
export const HIGHLIGHT_COLOR_PROPERTY = 'background-color';

export function isTextColorToken(value: unknown): value is TextColorToken {
  return (TEXT_COLOR_TOKENS as readonly unknown[]).includes(value);
}

export function isHighlightColorToken(
  value: unknown
): value is HighlightColorToken {
  return (HIGHLIGHT_COLOR_TOKENS as readonly unknown[]).includes(value);
}

/** The `color` value a text color token is stored as. */
export function textColorStyleValue(token: TextColorToken) {
  return `var(--md-text-${token})`;
}

/**
 * The `background-color` value a highlight token is stored as, or null for
 * the default color, which the `highlight` format shows on its own.
 */
export function highlightColorStyleValue(token: HighlightColorToken) {
  if (token === DEFAULT_HIGHLIGHT_COLOR) return null;
  return `var(--md-highlight-${token})`;
}

const TEXT_COLOR_VALUE = /^var\(--md-text-([a-z]+)\)$/;
const HIGHLIGHT_COLOR_VALUE = /^var\(--md-highlight-([a-z]+)\)$/;

/** The token a stored `color` value names, or null for none or unknown. */
export function parseTextColorStyleValue(
  value: string | null | undefined
): TextColorToken | null {
  const token = value?.trim().match(TEXT_COLOR_VALUE)?.[1];
  return isTextColorToken(token) ? token : null;
}

/**
 * The token a highlighted node shows, from its stored `background-color`
 * value: the default color when it has none or an unknown one.
 */
export function parseHighlightColorStyleValue(
  value: string | null | undefined
): HighlightColorToken {
  const token = value?.trim().match(HIGHLIGHT_COLOR_VALUE)?.[1];
  return isHighlightColorToken(token) ? token : DEFAULT_HIGHLIGHT_COLOR;
}

/** Reads one declaration from a node's inline style string. */
export function readStyleProperty(style: string, property: string) {
  for (const declaration of style.split(';')) {
    const colon = declaration.indexOf(':');
    if (colon < 0) continue;
    if (declaration.slice(0, colon).trim() === property) {
      return declaration.slice(colon + 1).trim();
    }
  }
  return null;
}

/** The text color and highlight color stored on a text node. */
export function readTextStyleColors(node: {
  getStyle(): string;
  hasFormat(format: 'highlight'): boolean;
}): {
  color: TextColorToken | null;
  highlight: HighlightColorToken | null;
} {
  const style = node.getStyle();
  return {
    color: parseTextColorStyleValue(
      readStyleProperty(style, TEXT_COLOR_PROPERTY)
    ),
    highlight: node.hasFormat('highlight')
      ? parseHighlightColorStyleValue(
          readStyleProperty(style, HIGHLIGHT_COLOR_PROPERTY)
        )
      : null,
  };
}

/** Paragraph and heading alignments other than the default, left. */
export const TEXT_ALIGNMENTS = ['center', 'right'] as const;
export type TextAlignment = 'left' | (typeof TEXT_ALIGNMENTS)[number];

export function isStoredTextAlignment(
  value: unknown
): value is (typeof TEXT_ALIGNMENTS)[number] {
  return (TEXT_ALIGNMENTS as readonly unknown[]).includes(value);
}
