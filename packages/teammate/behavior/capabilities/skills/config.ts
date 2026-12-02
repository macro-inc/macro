import type { ModelChoice } from '../../agent/pi/models.ts';
/**
 * The model that picks each browser step and finds fields on the Claude
 * path: the fast one the gateway allows, since it runs every step.
 */
export const stepModel: ModelChoice = {
  provider: 'anthropic',
  id: 'claude-haiku-4-5',
};

/** The work log of skill runs: one line per run, with what it touched. */
export const logStream = 'skills';

/** The owner's switches, in the agent's repository: `config/skills.json`. */
export const configDirectory = 'config';
export const switchesFile = 'skills.json';

/** The model a self skill thinks with: reflection is judgment, so not the step model. */
export const thinkModel: ModelChoice = {
  provider: 'anthropic',
  id: 'claude-sonnet-5-5',
};
/** Where self skills keep their record in memory: the changes log, and reflections. */
export const selfOwner = 'self';
export const changesFile = 'changes.jsonl';
export const reflectionsDirectory = 'reflections';
