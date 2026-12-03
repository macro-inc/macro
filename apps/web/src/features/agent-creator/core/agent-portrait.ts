// Generated portraits, from the agents view's New agent dialog (#12978, by
// Jacob): a soft two-tone gradient with a pair of eyes.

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

/** The part of a portrait a person picks: its colour and background. */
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

/** A look for a new agent: a colour at random, over waves. */
export function randomLook(random: () => number = Math.random): AgentLook {
  const colour =
    PORTRAIT_COLOURS[Math.floor(random() * PORTRAIT_COLOURS.length)] ??
    PORTRAIT_COLOURS[0];
  return { colour, background: 'waves' };
}
