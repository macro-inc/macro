/**
 * Skills: whole jobs on websites and accounts (sign in, sign up, read the
 * code from my mailbox), each a typed, tested, versioned contract with code
 * that does it in steps. The agent finds one by the job it has, reads its
 * contract, and runs it with input; it gets back a closed outcome.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Section } from '../../events/handlers/prompt.ts';
import {
  contract,
  type Found,
  findByText,
  type GuideListed,
  guideContract,
  guideName,
  type Listed,
  resolve,
  type SkillRun,
  unknownSkill,
} from './library.ts';
import { suggestion } from './routing.ts';

/** What the skills area gives its functions. */
export type Skills = {
  /** Every skill the agent has, the package's and its own, whether on or off: for the catalog. */
  readonly all: () => readonly Listed[];
  /** The package's guides: Agent Skills the brain applies itself, never run. */
  readonly guides: () => readonly GuideListed[];
  /** Every skill the agent has, with the ones turned off now marked. */
  readonly list: () => Promise<readonly Listed[]>;
  /**
   * The skills that fit a wake's request, routed by the decision model;
   * none when it is slow or down.
   */
  readonly suggest: (wake: {
    readonly event: string;
    readonly request: string;
  }) => Promise<readonly Listed[]>;
  /** Runs a skill with the agent's real steps (`library.ts` `run`, in a span, with a work-log line). */
  readonly run: (request: {
    readonly name: string;
    readonly input: unknown;
  }) => Promise<SkillRun>;
};

export type SkillsContext = { readonly skills: Skills };

/**
 * The skills that might do `task` (a job in your own words: "sign in to
 * linear.app with the team's login"), best first, at most three: each one's
 * full name and when to use it. None means do it by hand.
 */
export const findSkills = async (
  { skills }: SkillsContext,
  { task }: { readonly task: string }
): Promise<readonly Found[]> => {
  if (task.trim() === '') throw new Error('task: empty');
  return findByText(await skills.list(), task, skills.guides());
};

/**
 * A skill's whole contract by its name (`log-in`, or a full name such as
 * `macro/log-in`): when to use it, its input and output, what it needs and
 * checks first, and its guidance.
 */
export const describeSkill = async (
  { skills }: SkillsContext,
  { name }: { readonly name: string }
): Promise<string> => {
  const all = await skills.list();
  const listed = resolve(all, name);
  if (listed !== undefined) return contract(listed);
  const guide = guideOf(skills.guides(), name);
  if (guide !== undefined) return guideContract(guide);
  throw new Error(unknownSkill(name, all));
};

/**
 * Runs a skill on `input` (its contract says what that is) and returns how
 * it ended: `ok` with its output, `blocked` (something outside it: do the
 * job by hand, or later), `needs_owner` with the question to ask, or
 * `failed`. A bare name runs your own skill of that name first, then the
 * package's; a full name (`macro/log-in`) runs exactly that one.
 */
export const runSkill = (
  { skills }: SkillsContext,
  request: { readonly name: string; readonly input: unknown }
): Promise<SkillRun> => {
  if (request.name.trim() === '') throw new Error('name: empty');
  const guide = guideOf(skills.guides(), request.name);
  if (guide !== undefined)
    throw new Error(
      `${guideName(guide)} is a guide, not run: your brain applies it when it fits. ${guide.never}`
    );
  return skills.run(request);
};

/** The guide `name` means: `humanizer` or `macro/humanizer`. */
const guideOf = (
  guides: readonly GuideListed[],
  name: string
): GuideListed | undefined =>
  guides.find((guide) => guide.name === name || guideName(guide) === name);

export const skillsModule = module({
  name: 'skills',
  summary:
    'Jobs on websites and accounts, done for you: findSkills(task), describeSkill(name), runSkill(name, input).',
  docs: [
    'A skill does a whole job (sign in, sign up, read a code from your mailbox) the same tested way every time, faster and cheaper than doing it step by step. Before a job like that, findSkills with the job in your words; when one fits, describeSkill it and runSkill it.',
    'Only `failed` means the skill went wrong. On `blocked` or `failed`, do the job by hand as you would have, and say in your report that the skill did not do it.',
  ].join('\n\n'),
  file: import.meta.path,
  functions: { findSkills, describeSkill, runSkill },
});

export const skillsCapabilities =
  behavior<SkillsContext>().capability(skillsModule);

/** The wake's suggested skills, at the end of its system prompt: nothing when none fits. */
export const showSkills: Section<SkillsContext> = async (
  { wake, add },
  { skills }
) => {
  const suggested = await skills.suggest({
    event: wake.event.name,
    request: wake.request,
  });
  if (suggested.length > 0) add(suggestion(suggested));
};
