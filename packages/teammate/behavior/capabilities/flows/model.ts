/**
 * A flow: an errand done once in the browser, kept as a script that does it
 * again without the agent's loop. Its definition says what it needs; each
 * version is a script of its own, never rewritten, so an old one can be run
 * again (`rollbackFlow`). Pure: the rules and the shapes read back from disk.
 */
import { z } from 'zod';
import type { Credential } from '../credentials/runtime.ts';
import { CredentialSchema } from '../credentials/wire.ts';
import { limits } from './config.ts';

/** How a flow runs: calls to a vendor's API with a vault item, or a script on a page signed in by a cookie jar. */
export type FlowKind = 'api' | 'browser';

/**
 * How a flow signs in again when its session is gone: a fresh cookie jar
 * from your own signed-in browser, or not at all (a person signs in).
 */
export type ReauthKind = 'browser-jar' | 'none';

/** What a flow takes as input, by name. */
export type FlowInputSpec = {
  readonly description: string;
  readonly required: boolean;
};

/** A flow's definition: the same for every version unless a version changes it. */
export type FlowDefinition = {
  /** One line: what it gets done. */
  readonly goal: string;
  readonly kind: FlowKind;
  readonly inputs: Readonly<Record<string, FlowInputSpec>>;
  /**
   * Vault items the script sends requests with, by the name the script
   * uses (`api.request({ credential: 'stripe', ... })`). The values never
   * reach the script: the agent's process sends them.
   */
  readonly credentials: Readonly<Record<string, Credential>>;
  /** Hosts it talks to: a cookie jar keeps these hosts' cookies only. */
  readonly hosts: readonly string[];
  /** Where the site sends someone who isn't signed in: landing there means the session is gone. */
  readonly loginUrl?: string;
  readonly reauth: ReauthKind;
  /** Whether a real run changes anything. A dry run stops at the first write either way. */
  readonly writes: boolean;
};

/** Why a version exists. */
export type VersionCause =
  | { readonly kind: 'saved' }
  | { readonly kind: 'optimized'; readonly optimizeId: string }
  | {
      readonly kind: 'repaired';
      readonly from: number;
      readonly failingRunId: string;
    };

/** One version: its definition, its script's hash, and why it was made. */
export type FlowVersion = {
  readonly version: number;
  readonly createdAt: string;
  readonly definition: FlowDefinition;
  /** sha256 of the script as saved: a script changed by hand is refused, never run unchecked. */
  readonly scriptHash: string;
  readonly cause: VersionCause;
};

/** Why a flow is parked: a person must act before it runs again. */
export type Parked = {
  readonly at: string;
  readonly reason: 'repairs-failed' | 'human-sign-in';
  /** The later task it was parked as. */
  readonly taskId?: string;
};

/** `flow.json`: every version, which one runs, and whether it is parked. */
export type FlowIndex = {
  readonly name: string;
  readonly current: number;
  readonly versions: readonly FlowVersion[];
  readonly parked?: Parked;
};

/** A name: its directory, and how it is asked for. */
const namePattern = /^[a-z0-9][a-z0-9-]*$/;
const hostPattern = /^[a-z0-9.-]+\.[a-z0-9-]+$/;
const inputPattern = /^[a-zA-Z][a-zA-Z0-9_]*$/;

/** Everything wrong with a name; none means it may be used. */
export const nameProblems = (name: string): readonly string[] =>
  namePattern.test(name) && name.length <= limits.nameChars
    ? []
    : [
        `name: lower case letters, digits and dashes, up to ${limits.nameChars}, not ${JSON.stringify(name)}`,
      ];

const urlOk = (text: string): boolean => {
  if (!URL.canParse(text)) return false;
  return new URL(text).protocol === 'https:';
};

/** Everything wrong with a definition; none means it may be saved. */
export const definitionProblems = (
  definition: FlowDefinition
): readonly string[] => {
  const problems: string[] = [];
  const goal = definition.goal.trim();
  if (goal === '' || goal.includes('\n') || goal.length > limits.goalChars)
    problems.push(`goal: one line of at most ${limits.goalChars} characters`);
  if (definition.hosts.length === 0) problems.push('hosts: name at least one');
  for (const host of definition.hosts)
    if (!hostPattern.test(host))
      problems.push(`hosts: not a host name: ${host}`);
  for (const [input, spec] of Object.entries(definition.inputs)) {
    if (!inputPattern.test(input))
      problems.push(`inputs: ${input} isn't an identifier`);
    if (spec.description.trim() === '')
      problems.push(`inputs: ${input} has no description`);
  }
  for (const name of Object.keys(definition.credentials))
    if (!inputPattern.test(name))
      problems.push(`credentials: ${name} isn't an identifier`);
  if (definition.loginUrl !== undefined && !urlOk(definition.loginUrl))
    problems.push('loginUrl: an https URL');
  if (definition.kind === 'api' && definition.reauth !== 'none')
    problems.push(
      'reauth: an api flow signs in with its vault items, so its reauth is none'
    );
  if (definition.kind === 'browser' && definition.loginUrl === undefined)
    problems.push(
      'loginUrl: a browser flow says where a lost session lands, so a run can tell'
    );
  return problems;
};

/** The input a run was given, checked against what the flow takes. */
export const inputProblems = (
  definition: Pick<FlowDefinition, 'inputs'>,
  input: Readonly<Record<string, unknown>>
): readonly string[] => [
  ...Object.keys(input)
    .filter((name) => !Object.hasOwn(definition.inputs, name))
    .map((name) => `input: the flow takes no ${name}`),
  ...Object.entries(definition.inputs)
    .filter(([name, spec]) => spec.required && input[name] === undefined)
    .map(([name]) => `input: ${name} is required`),
];

/** The version that runs now. */
export const currentVersion = (index: FlowIndex): FlowVersion | undefined =>
  index.versions.find(({ version }) => version === index.current);

export const versionOf = (
  index: FlowIndex,
  version: number
): FlowVersion | undefined =>
  index.versions.find((each) => each.version === version);

/** The number the next version gets: one past the highest, so a rolled-back flow never reuses one. */
export const nextVersion = (index: FlowIndex | undefined): number =>
  index === undefined
    ? 1
    : Math.max(...index.versions.map(({ version }) => version)) + 1;

const InputSpec = z.object({
  description: z.string(),
  required: z.boolean(),
});

export const DefinitionSchema: z.ZodType<FlowDefinition> = z.object({
  goal: z.string(),
  kind: z.enum(['api', 'browser']),
  inputs: z.record(z.string(), InputSpec),
  credentials: z.record(z.string(), CredentialSchema),
  hosts: z.array(z.string()),
  loginUrl: z.string().optional(),
  reauth: z.enum(['browser-jar', 'none']),
  writes: z.boolean(),
});

const CauseSchema: z.ZodType<VersionCause> = z.discriminatedUnion('kind', [
  z.object({ kind: z.literal('saved') }),
  z.object({ kind: z.literal('optimized'), optimizeId: z.string() }),
  z.object({
    kind: z.literal('repaired'),
    from: z.number().int(),
    failingRunId: z.string(),
  }),
]);

const VersionSchema: z.ZodType<FlowVersion> = z.object({
  version: z.number().int().positive(),
  createdAt: z.string(),
  definition: DefinitionSchema,
  scriptHash: z.string(),
  cause: CauseSchema,
});

/** `flow.json` read back: its shape, and a current version that exists. */
export const FlowIndexFile: z.ZodType<FlowIndex> = z
  .object({
    name: z.string(),
    current: z.number().int().positive(),
    versions: z.array(VersionSchema).min(1),
    parked: z
      .object({
        at: z.string(),
        reason: z.enum(['repairs-failed', 'human-sign-in']),
        taskId: z.string().optional(),
      })
      .optional(),
  })
  .refine(
    (index) => index.versions.some(({ version }) => version === index.current),
    { message: 'current names no version' }
  );
