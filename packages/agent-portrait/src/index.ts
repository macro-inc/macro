// Generated portraits of agent teammates, from the agents view's New agent
// dialog (#12978): a soft two-tone gradient with a pair of eyes. One drawing,
// as SVG markup, for every side that draws one: the web app on screen and for
// the picture it stores, and an agent drawing its own face.

/** One hue of a generated portrait: gradient stops, then its two soft shapes. */
export const PORTRAIT_COLOURS = [
  'blue',
  'teal',
  'magenta',
  'amber',
  'rose',
  'slate',
] as const;
export type PortraitColour = (typeof PORTRAIT_COLOURS)[number];

/** What is drawn over a portrait's gradient. */
export const PORTRAIT_BACKGROUNDS = ['waves', 'dunes', 'orbit'] as const;
export type PortraitBackground = (typeof PORTRAIT_BACKGROUNDS)[number];

export type PortraitPalette = {
  name: PortraitColour;
  dark: string;
  mid: string;
  light: string;
  darkShape: string;
  lightShape: string;
};

export const PORTRAIT_PALETTES: readonly PortraitPalette[] = [
  {
    name: 'blue',
    dark: '#34427F',
    mid: '#7C98D4',
    light: '#D3E3F4',
    darkShape: '#28346E',
    lightShape: '#EEF5FC',
  },
  {
    name: 'teal',
    dark: '#0D565E',
    mid: '#3FA598',
    light: '#C4E9DD',
    darkShape: '#093F4B',
    lightShape: '#E9F8F2',
  },
  {
    name: 'magenta',
    dark: '#6B1A9C',
    mid: '#C257AE',
    light: '#EFC8E2',
    darkShape: '#55128A',
    lightShape: '#FAE6F3',
  },
  {
    name: 'amber',
    dark: '#7A4A0E',
    mid: '#D9A441',
    light: '#F6E3B4',
    darkShape: '#633A08',
    lightShape: '#FCF3DC',
  },
  {
    name: 'rose',
    dark: '#8A2440',
    mid: '#DB7088',
    light: '#F6CFD6',
    darkShape: '#701A33',
    lightShape: '#FCEBEE',
  },
  {
    name: 'slate',
    dark: '#2F3A4A',
    mid: '#7E8FA6',
    light: '#D5DDE8',
    darkShape: '#242D3B',
    lightShape: '#EEF2F7',
  },
];

export const PORTRAIT_EYE_TILTS = [0, -12, 12] as const;

/** The part of a portrait a person (or the agent) picks: its colour and background. */
export type AgentLook = {
  colour: PortraitColour;
  background: PortraitBackground;
};

export type AgentPortrait = {
  palette: PortraitPalette;
  background: PortraitBackground;
  /** Degrees both eyes lean, so two agents of one hue still differ. */
  eyeTilt: (typeof PORTRAIT_EYE_TILTS)[number];
};

/** The side of the picture an agent stores, large enough for the biggest avatar drawn, at 2x. */
export const PORTRAIT_IMAGE_SIZE = 256;

const EYE_COLOR = '#0E1116';
const SVG_NAMESPACE = 'http://www.w3.org/2000/svg';
/** The gradient and filter ids of a standalone picture, alone in its document. */
const STANDALONE_ID = 'portrait';

function portraitPalette(colour: PortraitColour): PortraitPalette {
  const palette = PORTRAIT_PALETTES.find((item) => item.name === colour);
  // Every colour has a palette; the list above is checked by its test.
  if (!palette) throw new Error(`no palette for ${colour}`);
  return palette;
}

/** The portrait a look draws, with its eyes upright. */
export function portraitOf(look: AgentLook): AgentPortrait {
  return {
    palette: portraitPalette(look.colour),
    background: look.background,
    eyeTilt: 0,
  };
}

/** Where a portrait's background shapes go: the round face (40 by 40) or the banner (496 by 120). */
export type PortraitShape = 'face' | 'banner';

type Shapes = (dark: string, light: string) => string;

const BACKGROUND_SHAPES: Record<
  PortraitBackground,
  Record<PortraitShape, Shapes>
> = {
  waves: {
    face: (dark, light) =>
      `<path d="M-2 15C5 9 13 12 17 20s3 17-3 24H-2z" fill="${dark}" opacity="0.6"/>` +
      `<path d="M13-2c5 5 10 11 19 10 5-.5 10-3 10-3V-2z" fill="${light}" opacity="0.5"/>`,
    banner: (dark, light) =>
      `<path d="M-10 50C60 10 150 40 190 80s40 60-20 60H-10z" fill="${dark}" opacity="0.6"/>` +
      `<path d="M250-10c40 40 110 70 190 50 40-10 70-30 70-30V-10z" fill="${light}" opacity="0.45"/>`,
  },
  dunes: {
    face: (dark, light) =>
      `<path d="M-2 10c10-6 18 4 26 0s10-4 18-2V-2H-2z" fill="${light}" opacity="0.35"/>` +
      `<path d="M-2 23c8-5 14 3 22-1s14-6 22-2V44H-2z" fill="${dark}" opacity="0.45"/>` +
      `<path d="M-2 31c9-4 15 4 23 0s13-5 21-1V44H-2z" fill="${dark}" opacity="0.6"/>`,
    banner: (dark, light) =>
      `<path d="M0 25c100-30 190 20 280 0s130-20 216-10V0H0z" fill="${light}" opacity="0.3"/>` +
      `<path d="M0 70c80-30 150 20 250-5s160-35 246-10V120H0z" fill="${dark}" opacity="0.45"/>` +
      `<path d="M0 95c90-25 170 20 260 0s150-25 236-5V120H0z" fill="${dark}" opacity="0.6"/>`,
  },
  orbit: {
    face: (dark, light) =>
      `<circle cx="6" cy="36" r="34" fill="${light}" opacity="0.18"/>` +
      `<circle cx="6" cy="36" r="24" fill="${dark}" opacity="0.3"/>` +
      `<circle cx="6" cy="36" r="14" fill="${dark}" opacity="0.55"/>`,
    banner: (dark, light) =>
      `<circle cx="60" cy="130" r="170" fill="${light}" opacity="0.18"/>` +
      `<circle cx="60" cy="130" r="110" fill="${dark}" opacity="0.3"/>` +
      `<circle cx="60" cy="130" r="60" fill="${dark}" opacity="0.55"/>`,
  },
};

/** The soft shapes over a portrait's gradient, as SVG markup for `shape`. */
export function portraitBackgroundMarkup(
  background: PortraitBackground,
  palette: PortraitPalette,
  shape: PortraitShape
): string {
  return BACKGROUND_SHAPES[background][shape](
    palette.darkShape,
    palette.lightShape
  );
}

/**
 * The inside of a portrait's 40 by 40 SVG: its gradient, shapes, glow, rim and
 * eyes. Gradients and filters are looked up by document-wide id, so each
 * portrait on a page passes its own `id`.
 */
export function portraitFaceMarkup(
  portrait: AgentPortrait,
  id: string
): string {
  const { palette, background, eyeTilt } = portrait;
  return (
    '<defs>' +
    `<clipPath id="${id}-clip"><circle cx="20" cy="20" r="20"/></clipPath>` +
    `<linearGradient id="${id}-fill" x1="0" y1="1" x2="1" y2="0">` +
    `<stop offset="0" stop-color="${palette.dark}"/>` +
    `<stop offset="0.5" stop-color="${palette.mid}"/>` +
    `<stop offset="1" stop-color="${palette.light}"/>` +
    '</linearGradient>' +
    `<radialGradient id="${id}-rim" cx="0.5" cy="0.5" r="0.5">` +
    '<stop offset="0.7" stop-color="#000" stop-opacity="0"/>' +
    '<stop offset="1" stop-color="#000" stop-opacity="0.2"/>' +
    '</radialGradient>' +
    `<filter id="${id}-glow" x="-50%" y="-100%" width="200%" height="300%">` +
    '<feGaussianBlur stdDeviation="3.2"/>' +
    '</filter>' +
    '</defs>' +
    `<g clip-path="url(#${id}-clip)">` +
    `<rect width="40" height="40" fill="url(#${id}-fill)"/>` +
    portraitBackgroundMarkup(background, palette, 'face') +
    `<ellipse cx="19" cy="8" rx="12" ry="6" fill="#fff" opacity="0.2" filter="url(#${id}-glow)"/>` +
    `<rect width="40" height="40" fill="url(#${id}-rim)"/>` +
    `<rect x="13" y="15.5" width="4" height="7" rx="2" fill="${EYE_COLOR}" transform="rotate(${eyeTilt} 15 19)"/>` +
    `<rect x="23" y="15.5" width="4" height="7" rx="2" fill="${EYE_COLOR}" transform="rotate(${eyeTilt} 25 19)"/>` +
    '</g>'
  );
}

/**
 * A look's portrait as a standalone SVG document, `size` pixels square: the
 * picture an agent's face is stored as, drawn to a PNG of that size.
 */
export function portraitSvg(
  look: AgentLook,
  size: number = PORTRAIT_IMAGE_SIZE
): string {
  return (
    `<svg xmlns="${SVG_NAMESPACE}" viewBox="0 0 40 40" width="${size}" height="${size}">` +
    portraitFaceMarkup(portraitOf(look), STANDALONE_ID) +
    '</svg>'
  );
}
