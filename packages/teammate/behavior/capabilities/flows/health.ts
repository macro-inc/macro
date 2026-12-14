/**
 * How flows have been doing, from their log: per flow and version, runs and
 * success rate over a window, the last failures, and whether each repair
 * made things better (the new version's rate against the old one's). Pure.
 */
import { limits } from './config.ts';
import {
  entryAt,
  type FlowLogEntry,
  type RepairEntry,
  type RunEntry,
} from './log.ts';

export type VersionHealth = {
  readonly version: number;
  /** Runs that ran the script: ok, dry runs that reached a write, and failures. */
  readonly runs: number;
  readonly ok: number;
  readonly failed: number;
  /** Runs a person or a vault item held up: not the script's fault, and no repair fixes them. */
  readonly blocked: number;
  /** ok / (ok + failed); none without such runs. */
  readonly successRate: number | undefined;
  readonly lastRunAt: string | undefined;
};

export type Failure = {
  readonly runId: string;
  readonly version: number;
  readonly at: string;
  readonly outcome: RunEntry['outcome'];
  readonly errorClass?: string;
  readonly errorMessage?: string;
};

export type RepairVerdict = {
  readonly from: number;
  readonly to: number;
  readonly failingRunId: string;
  readonly at: string;
  readonly outcome: RepairEntry['outcome'];
  /** The old version's success rate in the window, and the new one's. */
  readonly before: number | undefined;
  readonly after: number | undefined;
  /** Whether the new version does better; none until it has run. */
  readonly improved: boolean | undefined;
};

export type FlowHealth = {
  readonly flow: string;
  /**
   * `healthy`: its latest run worked. `failing`: its latest run failed.
   * `blocked`: it waits on a person or a vault item. `unused`: no runs in
   * the window.
   */
  readonly status: 'healthy' | 'failing' | 'blocked' | 'unused';
  readonly versions: readonly VersionHealth[];
  readonly lastFailures: readonly Failure[];
  readonly repairs: readonly RepairVerdict[];
};

const succeeded = (entry: RunEntry): boolean =>
  entry.outcome === 'ok' || entry.outcome === 'dry-run';
const blocked = (entry: RunEntry): boolean =>
  entry.outcome === 'needs-human' || entry.outcome === 'missing-credential';

const rate = (ok: number, failed: number): number | undefined =>
  ok + failed === 0 ? undefined : ok / (ok + failed);

const versionHealth = (
  version: number,
  runs: readonly RunEntry[]
): VersionHealth => {
  const mine = runs.filter((run) => run.version === version);
  const ok = mine.filter(succeeded).length;
  const failed = mine.filter((run) => run.outcome === 'failed').length;
  return {
    version,
    runs: ok + failed,
    ok,
    failed,
    blocked: mine.filter(blocked).length,
    successRate: rate(ok, failed),
    lastRunAt: mine.at(-1)?.startedAt,
  };
};

/** Entries at or after `since`, oldest first. */
export const within = (
  entries: readonly FlowLogEntry[],
  since: Temporal.Instant
): readonly FlowLogEntry[] =>
  entries.filter(
    (entry) =>
      Temporal.Instant.compare(Temporal.Instant.from(entryAt(entry)), since) >=
      0
  );

/** One flow's health from its entries in the window, oldest first. */
export const healthOf = (
  flow: string,
  entries: readonly FlowLogEntry[]
): FlowHealth => {
  const mine = entries.filter((entry) => entry.flow === flow);
  const runs = mine.flatMap((entry) => (entry.kind === 'run' ? [entry] : []));
  const versions = [...new Set(runs.map(({ version }) => version))]
    .sort((left, right) => left - right)
    .map((version) => versionHealth(version, runs));
  const rateOf = (version: number) =>
    versions.find((each) => each.version === version)?.successRate;
  const repairs = mine.flatMap((entry): readonly RepairVerdict[] => {
    if (entry.kind !== 'repair') return [];
    const before = rateOf(entry.from);
    // A repair's own test run is how its version did, so it counts.
    const after = rateOf(entry.to);
    return [
      {
        from: entry.from,
        to: entry.to,
        failingRunId: entry.failingRunId,
        at: entry.startedAt,
        outcome: entry.outcome,
        before,
        after,
        improved: after === undefined ? undefined : after > (before ?? 0),
      },
    ];
  });
  const latest = runs.at(-1);
  const status: FlowHealth['status'] =
    latest === undefined
      ? 'unused'
      : succeeded(latest)
        ? 'healthy'
        : blocked(latest)
          ? 'blocked'
          : 'failing';
  const lastFailures = runs
    .filter((run) => !succeeded(run))
    .slice(-limits.failuresShown)
    .reverse()
    .map(
      (run): Failure => ({
        runId: run.runId,
        version: run.version,
        at: run.startedAt,
        outcome: run.outcome,
        ...(run.errorClass === undefined ? {} : { errorClass: run.errorClass }),
        ...(run.errorMessage === undefined
          ? {}
          : { errorMessage: run.errorMessage }),
      })
    );
  return { flow, status, versions, lastFailures, repairs };
};

/**
 * Failed repairs in a row since the flow last worked: what decides parking.
 * A run that worked, or a repair that did, starts the count again.
 */
export const failedRepairsInARow = (
  flow: string,
  entries: readonly FlowLogEntry[]
): number => {
  let count = 0;
  for (const entry of entries) {
    if (entry.flow !== flow) continue;
    if (entry.kind === 'run' && entry.outcome === 'ok') count = 0;
    if (entry.kind === 'repair')
      count = entry.outcome === 'failed' ? count + 1 : 0;
  }
  return count;
};
