/**
 * Flows: an errand you did once in the browser, kept as a named, versioned
 * script that does it again without your loop: through the vendor's API with
 * a vault item, or on a page signed in by a cookie jar from your own
 * browser. Runs, repairs and optimize passes are lines of the flows log, so
 * you can see whether a flow has been failing and whether a repair helped.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { fill } from '../../prompt/fill.ts';
import { maskSecretsIn } from '../../redaction/index.ts';
import { limits } from './config.ts';
import type { FlowsContext } from './context.ts';
import type { JarCapture, RunResult } from './engine.ts';
import { parkFlow } from './engine.ts';
import {
  type FlowHealth,
  failedRepairsInARow,
  healthOf,
  within,
} from './health.ts';
import type { FlowLogEntry } from './log.ts';
import {
  currentVersion,
  definitionProblems,
  type FlowDefinition,
  type FlowIndex,
  type FlowVersion,
  nameProblems,
  nextVersion,
  type Parked,
  type VersionCause,
  versionOf,
} from './model.ts';
import docs from './prompt.md' with { type: 'text' };
import { optimizeBrief } from './prompts.ts';
import { bareUrl } from './script.ts';

export type { JarCapture, RunResult } from './engine.ts';
export type { FlowHealth } from './health.ts';
export type { FlowLogEntry } from './log.ts';
export type { FlowDefinition, FlowIndex } from './model.ts';
export type {
  ApiFlowArgs,
  BrowserFlowArgs,
  FlowArgs,
  FlowRequest,
} from './script.ts';

type Needs = Pick<FlowsContext, 'flows'>;

/** A flow as `listFlows` shows it. */
export type FlowSummary = {
  readonly name: string;
  readonly goal: string;
  readonly kind: FlowDefinition['kind'];
  readonly current: number;
  readonly versions: number;
  readonly writes: boolean;
  readonly parked?: Parked;
  readonly lastRun?: {
    readonly at: string;
    readonly version: number;
    readonly outcome: string;
  };
};

const indexOf = async (needs: Needs, name: string): Promise<FlowIndex> => {
  const index = await needs.flows.store.index(name);
  if (index === undefined) throw new Error(`no flow named ${name}`);
  return index;
};

/**
 * Your flows: each one's name, goal, kind, the version that runs, how many
 * versions it has, whether it writes, whether it is parked, and its last
 * run. Check here before doing an errand by hand: one that has a flow is
 * done with `runFlow`.
 */
export const listFlows = async (
  needs: Needs
): Promise<readonly FlowSummary[]> => {
  const names = await needs.flows.store.names();
  const entries = await needs.flows.store.entries();
  const summaries: FlowSummary[] = [];
  for (const name of names) {
    const index = await needs.flows.store.index(name).catch(() => undefined);
    const version = index === undefined ? undefined : currentVersion(index);
    if (index === undefined || version === undefined) continue;
    const last = entries.findLast(
      (entry) => entry.kind === 'run' && entry.flow === name
    );
    summaries.push({
      name,
      goal: version.definition.goal,
      kind: version.definition.kind,
      current: index.current,
      versions: index.versions.length,
      writes: version.definition.writes,
      ...(index.parked === undefined ? {} : { parked: index.parked }),
      ...(last?.kind === 'run'
        ? {
            lastRun: {
              at: last.startedAt,
              version: last.version,
              outcome: last.outcome,
            },
          }
        : {}),
    });
  }
  return summaries;
};

/**
 * Runs a flow's current version (or `version`) with `input`, and logs the
 * run. `dryRun` does everything up to the first write and says what it
 * would have done (`wouldDo`). `outcome`: `ok` with `output`; `dry-run`;
 * `failed`, with `repair`: get the answer the old way (by hand, in your
 * browser), then `repairFlow` with `repair.failingRunId`; `needs-human`: a
 * person must sign in, and the flow is parked; `missing-credential`: a
 * vault item it names can't be used (`missing`). A `parked` flow: do the
 * errand the old way.
 */
export const runFlow = (
  needs: Needs,
  {
    name,
    input,
    dryRun,
    version,
  }: {
    readonly name: string;
    readonly input?: Readonly<Record<string, unknown>>;
    readonly dryRun?: boolean;
    readonly version?: number;
  }
): Promise<RunResult> =>
  needs.flows.run({
    name,
    ...(input === undefined ? {} : { input }),
    ...(dryRun === undefined ? {} : { dryRun }),
    ...(version === undefined ? {} : { version }),
  });

/** Checks and writes a new version, without making it current. */
const addVersion = async (
  needs: Needs,
  {
    name,
    index,
    definition,
    script,
    cause,
  }: {
    readonly name: string;
    readonly index: FlowIndex | undefined;
    readonly definition: FlowDefinition;
    readonly script: string;
    readonly cause: VersionCause;
  }
): Promise<{ readonly index: FlowIndex; readonly version: FlowVersion }> => {
  const problems = [...nameProblems(name), ...definitionProblems(definition)];
  if (problems.length > 0) throw new Error(problems.join('; '));
  const number = nextVersion(index);
  const errors = await needs.flows.check({
    name,
    version: number,
    kind: definition.kind,
    source: script,
  });
  if (errors !== undefined)
    throw new Error(`the script doesn't type-check:\n${errors}`);
  await needs.flows.store.writeScript(name, number, script);
  const version: FlowVersion = {
    version: number,
    createdAt: isoText(needs.flows.clock.now()),
    definition,
    scriptHash: needs.flows.hash(script),
    cause,
  };
  return {
    index: {
      name,
      current: index?.current ?? number,
      versions: [...(index?.versions ?? []), version],
      ...(index?.parked === undefined ? {} : { parked: index.parked }),
    },
    version,
  };
};

/**
 * Saves a flow as a new version and makes it the one that runs; earlier
 * versions are kept for `rollbackFlow`. `script` is TypeScript exporting
 * `main(args)` (`FlowArgs`: `input`, `dryRun`, `api`, `write`, `page`),
 * type-checked before it is saved. Writes go through `api.request` (any
 * method but GET or HEAD) or `write(what, act)`, so a dry run stops before
 * them. Name vault items in `definition.credentials`, never a value: the
 * script never sees one. Test it with a dry run before relying on it.
 * `optimizeId` is the optimize pass this version came from.
 */
export const saveFlow = async (
  needs: Needs,
  {
    name,
    definition,
    script,
    optimizeId,
  }: {
    readonly name: string;
    readonly definition: FlowDefinition;
    readonly script: string;
    readonly optimizeId?: string;
  }
): Promise<{ readonly version: number }> => {
  const before = await needs.flows.store.index(name);
  const added = await addVersion(needs, {
    name,
    index: before,
    definition,
    script,
    cause:
      optimizeId === undefined
        ? { kind: 'saved' }
        : { kind: 'optimized', optimizeId },
  });
  const { parked: _was, ...rest } = added.index;
  await needs.flows.store.writeIndex({
    ...rest,
    current: added.version.version,
  });
  const at = isoText(needs.flows.clock.now());
  await needs.flows.store.append({
    kind: 'version',
    flow: name,
    action: 'saved',
    at,
    ...(before === undefined ? {} : { from: before.current }),
    to: added.version.version,
  });
  if (optimizeId !== undefined) {
    const started = (await needs.flows.store.entries()).find(
      (entry) =>
        entry.kind === 'optimize' &&
        entry.optimizeId === optimizeId &&
        entry.phase === 'started'
    );
    await needs.flows.store.append({
      kind: 'optimize',
      flow: name,
      optimizeId,
      phase: 'finished',
      at,
      version: added.version.version,
      ...(started?.kind === 'optimize'
        ? {
            durationMs: needs.flows.clock
              .now()
              .since(Temporal.Instant.from(started.at))
              .total('milliseconds'),
          }
        : {}),
    });
  }
  return { version: added.version.version };
};

/** What a repair came to. */
export type Repaired = {
  /** `repaired`: the new version passed its test and runs now. `failed`: it didn't; the old version stays. */
  readonly outcome: 'repaired' | 'failed';
  readonly from: number;
  readonly to: number;
  readonly testRunId: string;
  readonly test: RunResult;
  /** Parked after too many failed repairs: leave it until a person looks. */
  readonly parked?: Parked;
};

/**
 * Repairs a flow that failed: after you got the answer the old way, save
 * what you learned as version n+1 (`script`, and `definition` if it
 * changed), tested at once with `input` (a dry run when the flow writes, a
 * real run when it only reads). It runs only if the test passes; else the
 * old version stays. `failingRunId` is the failed run's id (`repair` in its
 * result). After two failed repairs in a row the flow is parked.
 */
export const repairFlow = async (
  needs: Needs,
  {
    name,
    failingRunId,
    script,
    definition,
    input,
  }: {
    readonly name: string;
    readonly failingRunId: string;
    readonly script: string;
    readonly definition?: FlowDefinition;
    readonly input?: Readonly<Record<string, unknown>>;
  }
): Promise<Repaired> => {
  const index = await indexOf(needs, name);
  const failing = (await needs.flows.store.entries()).find(
    (entry) =>
      entry.kind === 'run' &&
      entry.flow === name &&
      entry.runId === failingRunId
  );
  if (failing?.kind !== 'run' || failing.outcome !== 'failed')
    throw new Error(`${failingRunId} is no failed run of ${name}`);
  const from = versionOf(index, failing.version);
  if (from === undefined)
    throw new Error(`${name} has no version ${failing.version}`);
  const startedAt = needs.flows.clock.now();
  const added = await addVersion(needs, {
    name,
    index,
    definition: definition ?? from.definition,
    script,
    cause: { kind: 'repaired', from: from.version, failingRunId },
  });
  await needs.flows.store.writeIndex(added.index);
  const test = await needs.flows.run({
    name,
    version: added.version.version,
    dryRun: added.version.definition.writes,
    testing: failingRunId,
    ...(input === undefined ? {} : { input }),
  });
  const passed = test.outcome === 'ok' || test.outcome === 'dry-run';
  // The test run may have rewritten the index (it never does for a
  // non-current version, but read it again rather than assume).
  const now = await indexOf(needs, name);
  if (passed) {
    const { parked: _was, ...rest } = now;
    await needs.flows.store.writeIndex({
      ...rest,
      current: added.version.version,
    });
  }
  const endedAt = needs.flows.clock.now();
  await needs.flows.store.append({
    kind: 'repair',
    flow: name,
    from: from.version,
    to: added.version.version,
    failingRunId,
    testRunId: test.runId,
    startedAt: isoText(startedAt),
    endedAt: isoText(endedAt),
    durationMs: endedAt.since(startedAt).total('milliseconds'),
    outcome: passed ? 'repaired' : 'failed',
    ...(test.errorClass === undefined ? {} : { errorClass: test.errorClass }),
    ...(test.errorMessage === undefined
      ? {}
      : { errorMessage: test.errorMessage }),
  });
  const result = {
    outcome: passed ? ('repaired' as const) : ('failed' as const),
    from: from.version,
    to: added.version.version,
    testRunId: test.runId,
    test,
  };
  if (passed) return result;
  const inARow = failedRepairsInARow(name, await needs.flows.store.entries());
  if (inARow < limits.repairsBeforePark) return result;
  const parked = await parkFlow(
    needs.flows,
    now,
    from.version,
    'repairs-failed'
  );
  return { ...result, parked };
};

/**
 * Makes an earlier version the one that runs, e.g. when a repair made
 * things worse (`flowHealth`). Versions are never deleted.
 */
export const rollbackFlow = async (
  needs: Needs,
  { name, version }: { readonly name: string; readonly version: number }
): Promise<{ readonly from: number; readonly to: number }> => {
  const index = await indexOf(needs, name);
  if (versionOf(index, version) === undefined)
    throw new Error(
      `${name} has versions ${index.versions.map((each) => each.version).join(', ')}, not ${version}`
    );
  const { parked: _was, ...rest } = index;
  await needs.flows.store.writeIndex({ ...rest, current: version });
  await needs.flows.store.append({
    kind: 'version',
    flow: name,
    action: 'rollback',
    at: isoText(needs.flows.clock.now()),
    from: index.current,
    to: version,
  });
  return { from: index.current, to: version };
};

/**
 * The flows log, newest last: runs (outcome, version, duration, retries,
 * reauth, error class and masked message), repairs (from, to, the failing
 * run, outcome), optimize passes, version changes and parkings. `name`
 * narrows it to one flow, `kinds` to some kinds; `limit` is the newest
 * lines (50 by default, at most 500).
 */
export const flowLogs = async (
  needs: Needs,
  {
    name,
    kinds,
    limit,
  }: {
    readonly name?: string;
    readonly kinds?: readonly FlowLogEntry['kind'][];
    readonly limit?: number;
  } = {}
): Promise<readonly FlowLogEntry[]> => {
  const most = limit ?? limits.logsDefault;
  if (!Number.isInteger(most) || most < 1 || most > limits.logsMost)
    throw new Error(`limit: a whole number from 1 to ${limits.logsMost}`);
  return (await needs.flows.store.entries())
    .filter(
      (entry) =>
        (name === undefined || entry.flow === name) &&
        (kinds === undefined || kinds.includes(entry.kind))
    )
    .slice(-most);
};

/**
 * How your flows have been doing over the last `days` (7 by default): per
 * flow, its status (`healthy`, `failing`, `blocked`, `unused`), each
 * version's runs and success rate, the last failures, and each repair's
 * verdict (`improved`: the new version's rate beats the old one's). Read
 * it to see whether a flow has been failing and whether your fix helped.
 */
export const flowHealth = async (
  needs: Needs,
  { name, days }: { readonly name?: string; readonly days?: number } = {}
): Promise<
  readonly (FlowHealth & {
    readonly current: number;
    readonly parked?: Parked;
  })[]
> => {
  const window = days ?? limits.healthDays;
  if (!Number.isInteger(window) || window < 1 || window > limits.healthDaysMost)
    throw new Error(`days: a whole number from 1 to ${limits.healthDaysMost}`);
  const since = needs.flows.clock.now().subtract({ hours: 24 * window });
  const entries = within(await needs.flows.store.entries(), since);
  const names = name === undefined ? await needs.flows.store.names() : [name];
  const reports = [];
  for (const each of names) {
    const index = await indexOf(needs, each);
    reports.push({
      ...healthOf(each, entries),
      current: index.current,
      ...(index.parked === undefined ? {} : { parked: index.parked }),
    });
  }
  return reports;
};

/** A step of an errand, as you did it. */
export type RecordedStep = {
  /** What you did: `open`, `click`, `fill`, `api`, `read`, or your own word. */
  readonly action: string;
  /** Where: its query and fragment are dropped. */
  readonly url?: string;
  /** What it was for, or what you saw: secrets are masked. */
  readonly detail?: string;
};

/**
 * Records an errand you just did in the browser, as the source of its flow:
 * the goal in one line, what you were told (`guidance`), and the steps you
 * took. Secrets in it are masked and URLs lose their query; it is kept
 * privately. Then `optimizeFlow` turns it into a flow.
 */
export const recordFlow = async (
  needs: Needs,
  {
    name,
    goal,
    guidance,
    steps,
  }: {
    readonly name: string;
    readonly goal: string;
    readonly guidance?: string;
    readonly steps: readonly RecordedStep[];
  }
): Promise<{ readonly record: string }> => {
  const problems = nameProblems(name);
  if (problems.length > 0) throw new Error(problems.join('; '));
  if (goal.trim() === '' || goal.includes('\n'))
    throw new Error('goal: one line');
  if (steps.length === 0 || steps.length > limits.recordSteps)
    throw new Error(`steps: 1 to ${limits.recordSteps}`);
  const now = needs.flows.clock.now();
  const record = maskSecretsIn({
    name,
    goal: goal.trim(),
    recordedAt: isoText(now),
    ...(guidance === undefined ? {} : { guidance }),
    steps: steps.map((step) => ({
      action: step.action,
      ...(step.url === undefined ? {} : { url: bareUrl(step.url) }),
      ...(step.detail === undefined ? {} : { detail: step.detail }),
    })),
  }).value;
  const stamp = now.toString().replace(/[-:.]/g, '');
  return { record: await needs.flows.store.writeRecord(name, stamp, record) };
};

/**
 * Hands a recorded errand (or a flow that works but slowly) to an optimize
 * pass, a task of your own that runs later: it states the goal in one
 * line, reads the vendor's API docs, and saves the fastest path as a new
 * version: the API with a vault item when it can do the whole goal, else a
 * tested browser script with a cookie jar. Returns the pass's id.
 */
export const optimizeFlow = async (
  needs: Needs,
  { name, goal }: { readonly name: string; readonly goal: string }
): Promise<{ readonly optimizeId: string; readonly taskId: string }> => {
  const problems = nameProblems(name);
  if (problems.length > 0) throw new Error(problems.join('; '));
  if (goal.trim() === '' || goal.includes('\n'))
    throw new Error('goal: one line');
  const optimizeId = needs.flows.id();
  const paths = needs.flows.store.paths(name);
  const existing = await needs.flows.store.index(name);
  const taskId = await needs.flows.later({
    label: `Optimize the ${name} flow`,
    task: optimizeBrief({
      name,
      goal: goal.trim(),
      records: paths.records,
      current:
        existing === undefined ? 'none yet' : `version ${existing.current}`,
      optimizeId,
    }),
  });
  await needs.flows.store.append({
    kind: 'optimize',
    flow: name,
    optimizeId,
    phase: 'started',
    at: isoText(needs.flows.clock.now()),
    taskId,
  });
  return { optimizeId, taskId };
};

/**
 * Takes a fresh cookie jar for a browser flow from your own browser, which
 * must be signed in to the flow's site: sign in there first (a skill, or by
 * hand). The jar keeps only the flow's hosts' cookies, is stored encrypted
 * and never shown, and says when it runs out. `empty`: your browser isn't
 * signed in there.
 */
export const captureCookieJar = async (
  needs: Needs,
  { name }: { readonly name: string }
): Promise<JarCapture> => {
  await indexOf(needs, name);
  return needs.flows.captureJar(name);
};

export const flowsModule = module({
  name: 'flows',
  summary:
    'Errands you did once in the browser, kept as named, versioned scripts that run again without you: list, run (with a dry run), record, optimize, save, repair, roll back, and read their logs and health.',
  docs: fill(docs),
  file: import.meta.path,
  functions: {
    listFlows,
    runFlow,
    saveFlow,
    repairFlow,
    rollbackFlow,
    flowLogs,
    flowHealth,
    recordFlow,
    optimizeFlow,
    captureCookieJar,
  },
});

export const flowsCapabilities =
  behavior<FlowsContext>().capability(flowsModule);
