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

export function portraitPalette(colour: PortraitColour): PortraitPalette {
  return (
    PORTRAIT_PALETTES.find((palette) => palette.name === colour) ??
    PORTRAIT_PALETTES[0]
  );
}

export function portraitLook(portrait: AgentPortrait): AgentLook {
  return { colour: portrait.palette.name, background: portrait.background };
}

/** A portrait wearing a picked look; its eyes stay as they were. */
export function withLook(
  portrait: AgentPortrait,
  look: AgentLook | undefined
): AgentPortrait {
  if (!look) return portrait;
  return {
    ...portrait,
    palette: portraitPalette(look.colour),
    background: look.background,
  };
}

/** The portrait of the agent at `position` in the order agents were made. */
function portraitAt(position: number): AgentPortrait {
  const round = Math.floor(position / PORTRAIT_PALETTES.length);
  return {
    palette: PORTRAIT_PALETTES[position % PORTRAIT_PALETTES.length],
    background: 'waves',
    // A hue comes round again only with the next eye tilt.
    eyeTilt: PORTRAIT_EYE_TILTS[round % PORTRAIT_EYE_TILTS.length],
  };
}

type PortraitSubject = { id: string; createdAt?: number };

/** Oldest first; agents of unknown age keep their given order at the end. */
function byCreation(agents: readonly PortraitSubject[]): PortraitSubject[] {
  return agents
    .map((agent, index) => ({ agent, index }))
    .sort((a, b) => {
      const left = a.agent.createdAt ?? Number.POSITIVE_INFINITY;
      const right = b.agent.createdAt ?? Number.POSITIVE_INFINITY;
      return left === right ? a.index - b.index : left - right;
    })
    .map((item) => item.agent);
}

/**
 * A generated portrait for every agent without a picture. An agent wears the
 * look picked for it; the rest are dealt hues in the order the agents were
 * made, so no dealt hue repeats until all are in use and a new agent never
 * changes the portrait of an older one.
 */
export function assignAgentPortraits(
  agents: readonly PortraitSubject[],
  lookOf: (agentId: string) => AgentLook | undefined = () => undefined
): Map<string, AgentPortrait> {
  const portraits = new Map<string, AgentPortrait>();
  byCreation(agents).forEach((agent, position) => {
    portraits.set(agent.id, withLook(portraitAt(position), lookOf(agent.id)));
  });
  return portraits;
}

/** The portrait the next agent made is dealt, for a new draft to start from. */
export function nextAgentPortrait(agentCount: number): AgentPortrait {
  return portraitAt(agentCount);
}
