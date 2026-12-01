/** One hue of a generated portrait: gradient stops, then its two soft shapes. */
export type PortraitPalette = {
  name: string;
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

export const PORTRAIT_EYE_TILTS = [-12, 0, 12] as const;

export type AgentPortrait = {
  palette: PortraitPalette;
  /** Degrees both eyes lean, so two agents of one hue still differ. */
  eyeTilt: (typeof PORTRAIT_EYE_TILTS)[number];
};

/** FNV-1a over the id's UTF-16 units: stable across sessions and devices. */
function hashId(id: string): number {
  let hash = 0x811c9dc5;
  for (let index = 0; index < id.length; index++) {
    hash ^= id.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return hash >>> 0;
}

/** The portrait an agent without a picture always gets, from its id alone. */
export function agentPortrait(agentId: string): AgentPortrait {
  const hash = hashId(agentId);
  const palette = PORTRAIT_PALETTES[hash % PORTRAIT_PALETTES.length];
  // The palette uses the low bits; the tilt reads higher ones so the two vary
  // independently.
  const tiltIndex = (hash >>> 8) % PORTRAIT_EYE_TILTS.length;
  return { palette, eyeTilt: PORTRAIT_EYE_TILTS[tiltIndex] };
}
