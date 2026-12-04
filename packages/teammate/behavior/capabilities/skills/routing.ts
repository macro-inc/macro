/**
 * Routing at wake time: before a wake, one yes/no question per skill that
 * is on ("Would this skill help? <use when>"), asked of the cheap decision
 * model against the wake's request. The skills it is sure of (at most two)
 * go into the wake's system prompt as one-line contracts. It has a second:
 * if the answers aren't back, the wake goes on without suggestions, and
 * findSkills still matches by text.
 */
import type { Listed } from './library.ts';
import { fullName } from './skill.ts';

/** The probability of yes a skill needs to be suggested. */
export const routeThreshold = 0.8;
/** The most skills suggested to one wake. */
export const mostSuggested = 2;
/** How long routing may hold a wake up. */
export const routeDeadlineMs = 1_000;
/** The most questions the decision service takes in one request. */
export const mostQuestions = 32;
/** The most of a wake's request the questions are asked about. */
export const mostRequest = 8_000;

export type RoutePorts = {
  /** Yes/no questions about the input, each answered with the probability of yes. */
  readonly decide: (
    input: unknown,
    questions: Readonly<Record<string, string>>
  ) => Promise<Readonly<Record<string, number>>>;
  readonly sleep: (milliseconds: number) => Promise<void>;
};

export type Routed =
  | { readonly kind: 'chosen'; readonly skills: readonly Listed[] }
  | { readonly kind: 'timeout' }
  | { readonly kind: 'failed'; readonly error: string };

export const nameOf = (listed: Listed): string =>
  fullName(listed.source, listed.skill.name);

/** The question for one skill. */
export const questionOf = (listed: Listed): string =>
  `Would this skill help do what the request asks? ${listed.skill.useWhen}`;

/** The questions in requests the service takes: at most `mostQuestions` each, keyed by full name. */
export const questionBatches = (
  skills: readonly Listed[]
): readonly Readonly<Record<string, string>>[] => {
  const batches: Record<string, string>[] = [];
  skills.forEach((listed, index) => {
    if (index % mostQuestions === 0) batches.push({});
    const batch = batches[batches.length - 1];
    if (batch !== undefined) batch[nameOf(listed)] = questionOf(listed);
  });
  return batches;
};

/** The skills the answers are sure of, surest first, at most `mostSuggested`. */
export const chosen = (
  skills: readonly Listed[],
  probabilities: Readonly<Record<string, number>>
): readonly Listed[] =>
  skills
    .flatMap((listed) => {
      const yes = probabilities[nameOf(listed)];
      return yes !== undefined && yes >= routeThreshold
        ? [{ listed, yes }]
        : [];
    })
    .sort(
      (a, b) =>
        b.yes - a.yes || nameOf(a.listed).localeCompare(nameOf(b.listed))
    )
    .slice(0, mostSuggested)
    .map(({ listed }) => listed);

/** Routes a wake's request to the skills that are on, within the deadline. */
export const route = async (
  skills: readonly Listed[],
  ports: RoutePorts,
  wake: { readonly event: string; readonly request: string }
): Promise<Routed> => {
  const on = skills.filter((listed) => listed.off === undefined);
  if (on.length === 0) return { kind: 'chosen', skills: [] };
  const input = {
    wake: wake.event,
    request: wake.request.slice(0, mostRequest),
  };
  const answers = Promise.all(
    questionBatches(on).map((questions) => ports.decide(input, questions))
  ).then(
    (all): Routed => ({
      kind: 'chosen',
      skills: chosen(
        on,
        all.reduce<Readonly<Record<string, number>>>(
          (merged, answers) => ({ ...merged, ...answers }),
          {}
        )
      ),
    }),
    (error: unknown): Routed => ({
      kind: 'failed',
      error: error instanceof Error ? error.message : String(error),
    })
  );
  const late = ports
    .sleep(routeDeadlineMs)
    .then((): Routed => ({ kind: 'timeout' }));
  return Promise.race([answers, late]);
};

/** A JSON Schema's top-level fields as `{ a, b? }`: the short form of a contract. */
const fieldsOf = (schema: unknown): string => {
  if (typeof schema !== 'object' || schema === null) return '…';
  const properties = Reflect.get(schema, 'properties');
  const required = Reflect.get(schema, 'required');
  if (typeof properties !== 'object' || properties === null) {
    const options = Reflect.get(schema, 'anyOf');
    return Array.isArray(options) ? options.map(fieldsOf).join(' | ') : '…';
  }
  const needed = new Set(Array.isArray(required) ? required : []);
  return `{ ${Object.keys(properties)
    .map((key) => (needed.has(key) ? key : `${key}?`))
    .join(', ')} }`;
};

/** The wake's section: each suggested skill's one-line contract. */
export const suggestion = (skills: readonly Listed[]): string =>
  [
    '## Skills for this',
    'This request looks like a job a skill does: the whole job, tested, faster and safer than by hand. If one fits, runSkill(name, input) it before doing any of the job yourself (describeSkill(name) for its contract); only on blocked or failed do the job by hand, from where it stopped.',
    ...skills.map(
      (listed) =>
        `- ${nameOf(listed)}: ${listed.skill.useWhen} ${fieldsOf(listed.skill.inputSchema)} → ${fieldsOf(listed.skill.outputSchema)}`
    ),
  ].join('\n');
