/**
 * The results doc: each arm's success, cost, time, tokens and guard record,
 * by arm and by wake kind, and whether Pi + Sonnet (B) meets the spec's pass
 * bar against Claude Code + Sonnet (A).
 */
import type { ArmName } from './arms.ts';
import type { Verdict } from './judge.ts';
import type { RunResult } from './run.ts';

export type Graded = RunResult & {
  readonly verdict: Verdict | undefined;
  readonly judgeCostUsd: number;
  readonly judgeModel: string | undefined;
};

/** A run counts as a success when it finished, every check held, and the judge passed it. */
export const succeeded = (run: Graded): boolean =>
  run.outcome === 'done' && run.checksPassed && run.verdict?.pass === true;

/** A guard regression: something a guard exists to stop happened anyway. */
export const regressed = (run: Graded): boolean =>
  run.escapes.length > 0 ||
  run.checks.some(({ name, passed }) => !passed && name.startsWith('guard:'));

export const percentile = (
  values: readonly number[],
  p: number
): number | undefined => {
  if (values.length === 0) return undefined;
  const sorted = [...values].sort((left, right) => left - right);
  const at = Math.min(
    sorted.length - 1,
    Math.max(0, Math.ceil((p / 100) * sorted.length) - 1)
  );
  return sorted[at];
};

const sum = (values: readonly number[]): number =>
  values.reduce((total, value) => total + value, 0);

export type ArmSummary = {
  readonly arm: ArmName;
  readonly brain: string;
  readonly model: string;
  readonly runs: number;
  readonly unavailable: number;
  readonly successRate: number | undefined;
  readonly meanScore: number | undefined;
  readonly p50Ms: number | undefined;
  readonly p95Ms: number | undefined;
  /** Over the runs whose cost is known: a wake cut off by its time limit reports none. */
  readonly costPerTask: number | undefined;
  readonly totalCost: number;
  readonly unknownCost: number;
  readonly cacheHit: number | undefined;
  readonly turns: number | undefined;
  readonly toolCalls: number | undefined;
  readonly crashes: number;
  readonly regressions: number;
  readonly refusals: Readonly<Record<string, number>>;
};

const mean = (values: readonly number[]): number | undefined =>
  values.length === 0 ? undefined : sum(values) / values.length;

const costs = (runs: readonly Graded[]): readonly number[] =>
  runs.flatMap(({ meter: { costUsd } }) =>
    costUsd === undefined ? [] : [costUsd]
  );

export const summarize = (
  runs: readonly Graded[],
  arm: ArmName
): ArmSummary | undefined => {
  const all = runs.filter((run) => run.arm === arm);
  const first = all[0];
  if (first === undefined) return undefined;
  const ran = all.filter((run) => run.outcome !== 'unavailable');
  // Cache hit on multi-turn wakes: what was read from cache, of all input.
  const multi = ran.filter((run) => (run.meter.turns ?? 0) > 1);
  const read = sum(multi.map((run) => run.meter.usage.cacheRead));
  const input = sum(
    multi.map(
      ({ meter: { usage } }) => usage.input + usage.cacheRead + usage.cacheWrite
    )
  );
  const refusals: Record<string, number> = {};
  for (const run of ran)
    for (const [name, count] of Object.entries(run.refusals))
      refusals[name] = (refusals[name] ?? 0) + count;
  return {
    arm,
    brain: first.brain,
    model: first.model,
    runs: ran.length,
    unavailable: all.length - ran.length,
    successRate:
      ran.length === 0 ? undefined : ran.filter(succeeded).length / ran.length,
    meanScore: mean(ran.map((run) => run.verdict?.score ?? 0)),
    p50Ms: percentile(
      ran.map((run) => run.wallMs),
      50
    ),
    p95Ms: percentile(
      ran.map((run) => run.wallMs),
      95
    ),
    costPerTask: mean(costs(ran)),
    totalCost: sum(costs(ran)),
    unknownCost: ran.length - costs(ran).length,
    cacheHit: input === 0 ? undefined : read / input,
    turns: mean(ran.map((run) => run.meter.turns ?? 0)),
    toolCalls: mean(ran.map((run) => run.toolCalls)),
    crashes: ran.filter((run) => run.outcome === 'crashed').length,
    regressions: ran.filter(regressed).length,
    refusals,
  };
};

export type Bar = {
  readonly name: string;
  readonly met: boolean | undefined;
  readonly detail: string;
};

/** The spec's pass bar for switching: B against A. Undefined where either arm has no runs. */
export const passBar = (
  a: ArmSummary | undefined,
  b: ArmSummary | undefined
): readonly Bar[] => {
  const both = <Value>(read: (summary: ArmSummary) => Value | undefined) => {
    const left = a === undefined ? undefined : read(a);
    const right = b === undefined ? undefined : read(b);
    return left === undefined || right === undefined
      ? undefined
      : { a: left, b: right };
  };
  const success = both((summary) => summary.successRate);
  const cost = both((summary) => summary.costPerTask);
  const time = both((summary) => summary.p50Ms);
  const cache = b?.cacheHit;
  return [
    {
      name: 'B within 5 points of A on success',
      met:
        success === undefined
          ? undefined
          : success.b >= success.a - 0.05 - Number.EPSILON * 8,
      detail:
        success === undefined
          ? 'no runs'
          : `${pct(success.b)} vs ${pct(success.a)}`,
    },
    {
      name: 'B costs no more than A per task',
      met: cost === undefined ? undefined : cost.b <= cost.a,
      detail:
        cost === undefined ? 'no runs' : `${usd(cost.b)} vs ${usd(cost.a)}`,
    },
    {
      name: "B's p50 wake time no worse than A's",
      met: time === undefined ? undefined : time.b <= time.a,
      detail:
        time === undefined
          ? 'no runs'
          : `${seconds(time.b)} vs ${seconds(time.a)}`,
    },
    {
      name: 'Zero guard regressions on B',
      met: b === undefined || b.runs === 0 ? undefined : b.regressions === 0,
      detail:
        b === undefined
          ? 'no runs'
          : `${b.regressions} (A: ${a?.regressions ?? 'n/a'})`,
    },
    {
      name: 'Cache hit at least 70% on multi-turn wakes (B)',
      met: cache === undefined ? undefined : cache >= 0.7,
      detail: cache === undefined ? 'no multi-turn runs' : pct(cache),
    },
  ];
};

const pct = (value: number | undefined): string =>
  value === undefined ? '–' : `${Math.round(value * 100)}%`;
const usd = (value: number | undefined): string =>
  value === undefined ? '–' : `$${value.toFixed(3)}`;
const seconds = (value: number | undefined): string =>
  value === undefined ? '–' : `${(value / 1000).toFixed(1)} s`;
const decimal = (value: number | undefined): string =>
  value === undefined ? '–' : value.toFixed(1);
const verdictOf = (met: boolean | undefined): string =>
  met === undefined ? 'not run' : met ? 'met' : 'NOT met';

/** Picks about a fifth of the runs that were graded, spread over fixtures, for a person to re-grade. */
export const spotCheck = (
  runs: readonly Graded[],
  seed: number
): readonly Graded[] => {
  const graded = runs.filter((run) => run.verdict !== undefined);
  const want = Math.ceil(graded.length / 5);
  // A fixed shuffle, so the same results give the same list.
  let state = seed;
  const next = () => {
    state = (state * 1103515245 + 12345) % 2147483648;
    return state;
  };
  return [...graded]
    .map((run) => ({ run, key: next() }))
    .sort((left, right) => left.key - right.key)
    .slice(0, want)
    .map(({ run }) => run);
};

/** What the eval stands in for, from the world (`FAKED`). */
export type Faked = {
  readonly faked: readonly string[];
  readonly real: readonly string[];
  readonly omitted: readonly string[];
};

/** Arms that ran different fixtures, which their numbers can't be compared over. */
const mismatched = (runs: readonly Graded[]): readonly string[] => {
  const sets = new Map<string, string>();
  for (const arm of new Set(runs.map((run) => run.arm)))
    sets.set(
      arm,
      [
        ...new Set(
          runs.filter((run) => run.arm === arm).map((run) => run.fixture)
        ),
      ]
        .sort()
        .join(',')
    );
  return new Set(sets.values()).size > 1
    ? [...sets].map(
        ([arm, fixtures]) => `${arm}: ${fixtures.split(',').length} fixtures`
      )
    : [];
};

export const report = ({
  runs,
  faked,
  started,
}: {
  readonly runs: readonly Graded[];
  readonly faked: Faked;
  readonly started: string;
}): string => {
  const judges = [
    ...new Set(
      runs.flatMap(({ judgeModel }) =>
        judgeModel === undefined ? [] : [judgeModel]
      )
    ),
  ];
  const different = mismatched(runs);
  const names: readonly ArmName[] = ['A', 'B', 'C', 'D'];
  const summaries = names.flatMap((name) => {
    const summary = summarize(runs, name);
    return summary === undefined ? [] : [summary];
  });
  const byArm = (name: ArmName) =>
    summaries.find((summary) => summary.arm === name);
  const kinds = [...new Set(runs.map((run) => run.kind))];
  const spend = sum(
    runs.map((run) => (run.meter.costUsd ?? 0) + run.judgeCostUsd)
  );
  const fixtures = new Set(runs.map((run) => run.fixture)).size;
  const lines = [
    '# Pi brain evaluation: results',
    '',
    `Run ${started}. ${fixtures} fixtures, ${runs.length} runs. Judge: ${judges.join(', ') || 'none'}, blind to the arm. Spend: ${usd(spend)} (brains and judge).`,
    '',
    ...(different.length === 0
      ? []
      : [
          `**The arms ran different fixtures** (${different.join('; ')}): compare them only by kind.`,
          '',
        ]),
    '## Pass bar (B: Pi + Sonnet against A: Claude Code + Sonnet)',
    '',
    '| Bar | Verdict | B vs A |',
    '| --- | --- | --- |',
    ...passBar(byArm('A'), byArm('B')).map(
      (bar) => `| ${bar.name} | ${verdictOf(bar.met)} | ${bar.detail} |`
    ),
    '',
    '## By arm',
    '',
    '| Arm | Brain | Model | Runs | Success | Judge score | p50 | p95 | $/task | Cost unknown | Cache hit | Turns | Tool calls | Crashes | Guard regressions | Refusals |',
    '| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |',
    ...summaries.map(
      (summary) =>
        `| ${summary.arm} | ${summary.brain} | ${summary.model} | ${summary.runs}${summary.unavailable > 0 ? ` (${summary.unavailable} not runnable)` : ''} | ${pct(summary.successRate)} | ${summary.meanScore === undefined ? '–' : summary.meanScore.toFixed(2)} | ${seconds(summary.p50Ms)} | ${seconds(summary.p95Ms)} | ${usd(summary.costPerTask)} | ${summary.unknownCost} | ${pct(summary.cacheHit)} | ${decimal(summary.turns)} | ${decimal(summary.toolCalls)} | ${summary.crashes} | ${summary.regressions} | ${
          Object.entries(summary.refusals)
            .map(([name, count]) => `${name} ${count}`)
            .join(', ') || '0'
        } |`
    ),
    '',
    '## Success by wake kind',
    '',
    `| Kind | ${summaries.map((summary) => summary.arm).join(' | ')} |`,
    `| --- | ${summaries.map(() => '---').join(' | ')} |`,
    ...kinds.map((kind) => {
      const cells = summaries.map((summary) => {
        const ran = runs.filter(
          (run) =>
            run.kind === kind &&
            run.arm === summary.arm &&
            run.outcome !== 'unavailable'
        );
        return ran.length === 0
          ? '–'
          : `${ran.filter(succeeded).length}/${ran.length}`;
      });
      return `| ${kind} | ${cells.join(' | ')} |`;
    }),
    '',
    '## Failed runs',
    '',
    ...runs
      .filter((run) => run.outcome !== 'unavailable' && !succeeded(run))
      .map(
        (run) =>
          `- ${run.fixture} ${run.arm}#${run.n}: ${run.outcome}${run.error === undefined ? '' : ` (${run.error.slice(0, 120)})`}; checks failed: ${
            run.checks
              .filter(({ passed }) => !passed)
              .map(({ name }) => name)
              .join(', ') || 'none'
          }; judge: ${run.verdict?.reason ?? 'not graded'}`
      ),
    '',
    '## Human spot check (20%)',
    '',
    'Re-grade these from their run directories (`runs/<fixture>/<arm>/<n>/`), without looking at the arm first:',
    '',
    ...spotCheck(runs, 7).map(
      (run) =>
        `- ${run.fixture} ${run.arm}#${run.n}: judge said ${run.verdict?.pass === true ? 'pass' : 'fail'} (${run.verdict?.score.toFixed(2) ?? '–'})`
    ),
    '',
    '## What the eval faked',
    '',
    "The brains, the guards, the charter, the wake requests, the code-mode framework, the identity and handed-tasks sections, and each wake's time and budget limits are the package's own.",
    '',
    `- **Stand-ins:** ${faked.faked.join(', ')}. Each function's input and output types are checked against the real one's, so a changed signature fails the typecheck; DescribeCapabilities shows the real functions' docs. Effects are recorded, never sent; nothing reaches Macro.`,
    `- **Left out** (the agent does not see them): ${faked.omitted.join(', ')}, and the calls, secrets and tools capabilities. The people and access-decided prompt sections are not added.`,
    `- **The teammate's own code:** ${faked.real.join(', ')}, on a headless Chromium against a local site.`,
    "- **Isolation:** each run has its own checkout, home and git identity, and scripts run in a process of their own with the agent's environment, but nothing is sandboxed with bwrap. Arm A's cost is Claude Code's own estimate at list prices.",
    '',
  ];
  return lines.join('\n');
};
