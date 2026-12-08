import type { AgentLook } from '@macro-inc/agent-portrait';

/**
 * The agent's face: a generated portrait in a picked colour and background,
 * or a picture the admin uploaded.
 */
export type AgentFace =
  | { kind: 'portrait'; look: AgentLook }
  | { kind: 'picture'; url: string };

/**
 * Where storing the face as the agent's picture is: not yet, under way,
 * done (`url` is `null` when the admin chose to go on without a picture),
 * or failed, which the Face step says, with Retry.
 */
export type FaceStore =
  | { kind: 'none' }
  | { kind: 'storing' }
  | { kind: 'stored'; url: string | null }
  | { kind: 'failed' };

/** Personalities the Personality step offers as a start. */
export const PERSONALITY_PRESETS = ['concise', 'friendly', 'thorough'] as const;

export type PersonalityPreset = (typeof PERSONALITY_PRESETS)[number];

/** Longest agent name, in characters; matches the server's limit. */
export const MAX_NAME_CHARS = 64;

/** Longest role or personality, in characters; matches the server's limit. */
export const MAX_PROFILE_CHARS = 4000;
