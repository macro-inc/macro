/** Preset faces an agent can wear; each is a static image the app serves. */
export const AGENT_FACE_PRESETS = ['sky', 'moss', 'ember', 'dusk'] as const;

export type AgentFacePreset = (typeof AGENT_FACE_PRESETS)[number];

/** The agent's face: the initial of its name, or a preset picture. */
export type AgentFace =
  | { kind: 'initial' }
  | { kind: 'preset'; preset: AgentFacePreset };

/** Where the app serves a preset face, from its own origin. */
export function agentFacePath(preset: AgentFacePreset): string {
  return `/agent-faces/${preset}.svg`;
}

/** Personalities the Personality step offers as a start. */
export const PERSONALITY_PRESETS = ['concise', 'friendly', 'thorough'] as const;

export type PersonalityPreset = (typeof PERSONALITY_PRESETS)[number];

/** Longest role or personality, in characters; matches the server's limit. */
export const MAX_PROFILE_CHARS = 4000;
