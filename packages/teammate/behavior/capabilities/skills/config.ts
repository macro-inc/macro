/**
 * The model that picks each browser step and finds fields on the Claude
 * path: the fast one the gateway allows, since it runs every step.
 */
export const stepModel = 'claude-haiku-4-5-20251001';

/** The work log of skill runs: one line per run, with what it touched. */
export const logStream = 'skills';

/** The owner's switches, in the agent's repository: `config/skills.json`. */
export const configDirectory = 'config';
export const switchesFile = 'skills.json';
