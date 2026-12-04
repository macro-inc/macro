/**
 * The daily rollup: day files of detail (failures, and the wakes digest)
 * older than `keep.detailDays` folded into one line per day and kind in
 * `state/memory/telemetry/daily.jsonl`, so the records stay bounded and the
 * counts stay. Pure parts here; the heartbeat's prune applies the rules.
 */
import { z } from 'zod';
import { jsonLine, parseLines } from '../../context/disk.ts';
import type { Rule } from '../heartbeat/prune.ts';
import { WakeLine } from '../jobs/wakes.ts';
import { FailureLine } from './failures.ts';

export const dailyFile = 'daily.jsonl';

/** One rollup line: a day, a kind, and its counts. */
export const DailyLine = z.object({
  day: z.string(),
  kind: z.enum(['failures', 'wakes']),
  /** By what (a failure's `name@version`, a wake's kind), then by outcome. */
  counts: z.record(z.string(), z.record(z.string(), z.number())),
  /** What the day's wakes cost, for `wakes`. */
  costUsd: z.number().optional(),
});
export type DailyLine = z.infer<typeof DailyLine>;

type Counts = Record<string, Record<string, number>>;

const count = (counts: Counts, what: string, outcome: string): void => {
  const row = counts[what] ?? {};
  row[outcome] = (row[outcome] ?? 0) + 1;
  counts[what] = row;
};

const asLine = (line: DailyLine): string =>
  jsonLine(DailyLine.parse(line)).trimEnd();

/** A day's failures: per `name@version`, each class and each outcome counted. */
export const foldFailures = (
  day: Temporal.PlainDate,
  lines: readonly string[]
): readonly string[] => {
  const counts: Counts = {};
  for (const failure of parseLines(FailureLine, lines.join('\n')))
    count(
      counts,
      `${failure.name}@${failure.version}`,
      failure.why ?? failure.wake ?? failure.errorClass
    );
  if (Object.keys(counts).length === 0) return [];
  return [asLine({ day: day.toString(), kind: 'failures', counts })];
};

/** A day's wakes: per kind, each outcome counted, and what they cost. */
export const foldWakes = (
  day: Temporal.PlainDate,
  lines: readonly string[]
): readonly string[] => {
  const counts: Counts = {};
  let costUsd = 0;
  for (const wake of parseLines(WakeLine, lines.join('\n'))) {
    count(counts, wake.kind, wake.outcome);
    costUsd += wake.costUsd;
  }
  if (Object.keys(counts).length === 0) return [];
  return [asLine({ day: day.toString(), kind: 'wakes', counts, costUsd })];
};

/** The rules that fold failures and the wakes digest into the daily rollup. */
export const rollupRules = ({
  failures,
  wakes,
  daily,
  days,
}: {
  /** The failure records' directory of day files. */
  readonly failures: string;
  /** The wakes digest's directory of day files. */
  readonly wakes: string;
  /** `daily.jsonl`. */
  readonly daily: string;
  /** Days of detail kept (`keep.detailDays`). */
  readonly days: number;
}): readonly Rule[] => [
  {
    kind: 'rollup',
    directory: failures,
    days,
    into: daily,
    fold: foldFailures,
  },
  { kind: 'rollup', directory: wakes, days, into: daily, fold: foldWakes },
];
