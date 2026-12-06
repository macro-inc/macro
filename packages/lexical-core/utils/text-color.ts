/**
 * Named text and background colors for document text. A color is stored in a
 * TextNode's `style` as a CSS variable named after the color, so every theme
 * (light, dark, inverted surfaces) resolves it, and only these names are read
 * back: any other style is ignored by the readers below.
 */
export const TEXT_COLORS = [
  'gray',
  'brown',
  'orange',
  'yellow',
  'green',
  'blue',
  'purple',
  'pink',
  'red',
] as const;

export type TextColor = (typeof TEXT_COLORS)[number];

/** Which of a text's two colors: its ink or the tint behind it. */
export type TextColorKind = 'text' | 'background';

export type TextColors = {
  text?: TextColor;
  background?: TextColor;
};

/** The CSS property each kind is stored under in a TextNode's style. */
export const TEXT_COLOR_CSS_PROPERTY: Record<TextColorKind, string> = {
  text: 'color',
  background: 'background-color',
};

const CSS_VARIABLE_PREFIX: Record<TextColorKind, string> = {
  text: '--md-text-',
  background: '--md-bg-',
};

export function isTextColor(value: string | undefined): value is TextColor {
  return TEXT_COLORS.some((color) => color === value);
}

/** The CSS value a kind of color is stored as, e.g. `var(--md-text-red)`. */
export function textColorCssValue(kind: TextColorKind, color: TextColor) {
  return `var(${CSS_VARIABLE_PREFIX[kind]}${color})`;
}

/** Reads a color stored as `var(--md-…)` back to its name. */
export function textColorFromCssValue(
  kind: TextColorKind,
  value: string
): TextColor | undefined {
  const trimmed = value.trim();
  return TEXT_COLORS.find(
    (color) => textColorCssValue(kind, color) === trimmed
  );
}

/** The palette colors a TextNode style holds; other declarations are ignored. */
export function readTextColors(style: string): TextColors {
  const colors: TextColors = {};
  for (const declaration of style.split(';')) {
    const separator = declaration.indexOf(':');
    if (separator === -1) continue;

    const property = declaration.slice(0, separator).trim();
    const value = declaration.slice(separator + 1);
    for (const kind of ['text', 'background'] as const) {
      if (property !== TEXT_COLOR_CSS_PROPERTY[kind]) continue;
      const color = textColorFromCssValue(kind, value);
      if (color) colors[kind] = color;
    }
  }
  return colors;
}

/**
 * The TextNode style for a pair of palette colors, written as Lexical's
 * `$patchStyleText` writes it so text colored either way merges.
 */
export function textColorsStyle(colors: TextColors): string {
  return (['text', 'background'] as const)
    .flatMap((kind) => {
      const color = colors[kind];
      if (!color) return [];
      return [
        `${TEXT_COLOR_CSS_PROPERTY[kind]}: ${textColorCssValue(kind, color)};`,
      ];
    })
    .join('');
}
