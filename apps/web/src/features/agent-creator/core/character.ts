import type { AgentLook } from './agent-portrait';

/**
 * The agent's face: a generated portrait in a picked colour and background,
 * or a picture the admin uploaded.
 */
export type AgentFace =
  | { kind: 'portrait'; look: AgentLook }
  | { kind: 'picture'; url: string };

/** Personalities the Personality step offers as a start. */
export const PERSONALITY_PRESETS = ['concise', 'friendly', 'thorough'] as const;

export type PersonalityPreset = (typeof PERSONALITY_PRESETS)[number];

/** Longest role or personality, in characters; matches the server's limit. */
export const MAX_PROFILE_CHARS = 4000;
