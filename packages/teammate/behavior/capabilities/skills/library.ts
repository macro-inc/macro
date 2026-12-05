/**
 * The skills an agent has, by full name, and the pure parts of finding,
 * describing and running one: which skill a name means, which skills a task
 * matches, the contract as text, and a run from input to outcome.
 */
import {
  type Skill as CatalogSkill,
  skill as catalogSkill,
} from '@macro-inc/muppet/core/capability';
import type { Kit } from './kit.ts';
import { blocked, describeOutcome, type Outcome } from './outcome.ts';
import { fullName, granted, type Skill, type Source } from './skill.ts';

/** A skill with where it comes from. */
export type Listed = {
  readonly source: Source;
  readonly skill: Skill;
  /** Why the skill is off right now (the owner turned it off, an operator hold), if it is. */
  readonly off?: string;
};

/** A bare name means the agent's own skill first, then its team's, then the package's. */
const precedence: readonly Source[] = ['own', 'team', 'macro'];

const fullOf = (listed: Listed): string =>
  fullName(listed.source, listed.skill.name);

/**
 * The skill `name` means: a full name (`macro/log-in`) exactly, or a bare
 * one (`log-in`) by precedence, so the agent's own version, tuned to its
 * owner's sites, wins and the package's stays reachable by its full name.
 */
export const resolve = (
  skills: readonly Listed[],
  name: string
): Listed | undefined =>
  name.includes('/')
    ? skills.find((listed) => fullOf(listed) === name)
    : precedence
        .map((source) =>
          skills.find(
            (listed) => listed.source === source && listed.skill.name === name
          )
        )
        .find((listed) => listed !== undefined);

/** Words that say nothing about which skill fits. */
const stopwords = new Set([
  'the',
  'and',
  'for',
  'you',
  'your',
  'with',
  'use',
  'when',
  'must',
  'that',
  'this',
  'from',
  'into',
  'are',
  'can',
  'its',
  'has',
  'have',
  'need',
  'needs',
  'want',
  'one',
  'out',
  'any',
  'all',
  'get',
  'will',
  'please',
]);

const words = (text: string): ReadonlySet<string> =>
  new Set(
    text
      .toLowerCase()
      .split(/[^a-z0-9]+/)
      .filter((word) => word.length >= 3 && !stopwords.has(word))
  );

/**
 * A guide in the library: an Agent Skill the brain loads itself, listed so
 * findSkills and describeSkill know it. It is never run.
 */
export type GuideListed = {
  readonly name: string;
  readonly useWhen: string;
  readonly never: string;
  readonly origin: 'vendored' | 'macro';
  readonly license: string;
  /** Its SKILL.md. */
  readonly file: string;
};

/** A guide's full name: package guides are `macro/<name>`, whoever wrote them. */
export const guideName = (guide: GuideListed): string => `macro/${guide.name}`;

/** The most skills a search returns. */
export const mostFound = 3;

/** A match: the full name, its "use when", and how many of the task's words it shares. */
export type Found = {
  readonly name: string;
  readonly useWhen: string;
  readonly score: number;
};

/**
 * The skills whose "use when" and name share the most words with `task`,
 * best first. Plain text match: what routing falls back to when the
 * decision service is slow or down.
 */
export const findByText = (
  skills: readonly Listed[],
  task: string,
  guides: readonly GuideListed[] = []
): readonly Found[] => {
  const wanted = words(task);
  const scored = (name: string, useWhen: string, offered: string) => ({
    name,
    useWhen,
    score: [...wanted].filter((word) => words(offered).has(word)).length,
  });
  const guided = guides.map((guide) =>
    scored(guideName(guide), guide.useWhen, `${guide.name} ${guide.useWhen}`)
  );
  return skills
    .filter((listed) => listed.off === undefined)
    .map((listed) => {
      const offered = words(`${listed.skill.name} ${listed.skill.useWhen}`);
      const score = [...wanted].filter((word) => offered.has(word)).length;
      return {
        name: fullOf(listed),
        useWhen: listed.skill.useWhen,
        score,
      };
    })
    .concat(guided)
    .filter((found) => found.score > 0)
    .sort((a, b) => b.score - a.score || a.name.localeCompare(b.name))
    .slice(0, mostFound);
};

const needsText = (listed: Listed): string => {
  const { needs } = listed.skill;
  const parts = [
    ...(needs.browser === true ? ['browser'] : []),
    ...(['secrets', 'mailbox', 'chat', 'self'] as const).flatMap((area) => {
      const grants = needs[area];
      return grants === undefined || grants.length === 0
        ? []
        : [`${area} (${grants.join(', ')})`];
    }),
  ];
  return parts.length === 0 ? 'nothing' : parts.join(', ');
};

/** The whole contract, for describeSkill and the catalog. */
export const contract = (listed: Listed): string => {
  const { skill } = listed;
  return [
    `## ${fullOf(listed)} (skill, version ${skill.version})`,
    ...(listed.off === undefined
      ? []
      : [`Off: ${listed.off}. runSkill returns blocked; do the job by hand.`]),
    skill.useWhen,
    `Input (JSON Schema): ${JSON.stringify(skill.inputSchema)}`,
    `Output (JSON Schema): ${JSON.stringify(skill.outputSchema)}`,
    `Needs: ${needsText(listed)}.`,
    ...(skill.preconditions.length === 0
      ? []
      : [`Checked first: ${skill.preconditions.join('; ')}.`]),
    ...(skill.guidance.trim() === '' ? [] : [skill.guidance.trim()]),
    `Run it with runSkill(context, { name: '${fullOf(listed)}', input }). It returns { skill, version, outcome }: outcome is ok (with output), blocked (something outside the skill: do the job by hand or later), needs_owner (ask them), or failed.`,
  ].join('\n\n');
};

/** A guide's description: what it is for and never for, and where its instructions are. */
export const guideContract = (guide: GuideListed): string =>
  [
    `## ${guideName(guide)} (guide, ${guide.origin === 'vendored' ? `vendored, ${guide.license}` : guide.license})`,
    guide.useWhen,
    guide.never,
    `It isn't run with runSkill: your brain loads it and applies it when it fits. Its instructions: ${guide.file}.`,
  ].join('\n\n');

/** The skills as catalog entries, so `describe` knows them by full name. */
export const catalogEntries = (
  skills: readonly Listed[],
  guides: readonly GuideListed[] = []
): readonly CatalogSkill[] => [
  ...skills.map((listed) =>
    catalogSkill({
      name: fullOf(listed),
      version: listed.skill.version,
      summary: listed.skill.useWhen,
      docs: contract(listed),
    })
  ),
  ...guides.map((guide) =>
    catalogSkill({
      name: guideName(guide),
      version: 1,
      summary: guide.useWhen,
      docs: guideContract(guide),
    })
  ),
];

/** What a run returns to the agent. */
export type SkillRun = {
  /** The full name it ran under. */
  readonly skill: string;
  readonly version: number;
  readonly source: Source;
  readonly outcome: Outcome<unknown>;
};

/** Why `runSkill` refused to start: the caller's mistake, not the skill's. */
export const unknownSkill = (name: string, skills: readonly Listed[]): string =>
  `no skill "${name}". Skills: ${skills.map(fullOf).join(', ') || 'none'}`;

/**
 * Runs the skill `name` on `input`, with a kit cut down to its needs.
 * Throws when there is no such skill or the input doesn't fit it: those are
 * the caller's mistakes, never the skill's outcome.
 */
export const run = async (
  skills: readonly Listed[],
  kit: Kit,
  { name, input }: { readonly name: string; readonly input: unknown }
): Promise<SkillRun> => {
  const listed = resolve(skills, name);
  if (listed === undefined) throw new Error(unknownSkill(name, skills));
  const started = listed.skill.start(input);
  if (started.kind === 'invalid')
    throw new Error(`${fullOf(listed)}: ${started.issues}`);
  const outcome =
    listed.off === undefined
      ? await started.run(granted(kit, listed.skill.needs))
      : blocked(listed.off);
  return {
    skill: fullOf(listed),
    version: listed.skill.version,
    source: listed.source,
    outcome,
  };
};

/** One line for a log: the skill, its version and how it ended, never input or output values. */
export const runLine = (ran: SkillRun): string =>
  `${ran.skill}@${ran.version}: ${describeOutcome(ran.outcome)}`;
