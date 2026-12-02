import type {
  DayUsage,
  ModelUsage,
  RoutineUsageSummary,
  RunUsage,
  RunUsagePart,
  StepUsage,
  UsageSource,
  UsageTotals,
} from '@service-scheduled-action/generated/schemas';
import { addDays, eachDayOfInterval, format, startOfDay } from 'date-fns';
import { match } from 'ts-pattern';
import type { HistoryRecord } from './history';
import type { StepDraft } from './routine-steps';
import { matchesFilter, type RunFilter } from './run-summary';

/**
 * How usage reads: a share of the monthly AI allowance, as Settings › Usage
 * shows it, or tokens for a plan without an allowance to share.
 */
export type UsageUnit =
  | { kind: 'allowance'; includedCents: number }
  | { kind: 'tokens' };

/** The plan facts usage needs, from the AI billing summary. */
export type UsagePlan = {
  unlimited: boolean;
  includedCents: number;
  /** The billing period "This cycle" reads. */
  periodStart: string;
};

export function usageUnit(plan: UsagePlan): UsageUnit {
  return plan.unlimited || plan.includedCents <= 0
    ? { kind: 'tokens' }
    : { kind: 'allowance', includedCents: plan.includedCents };
}

/** The windows the usage summary reads. */
export type UsageWindow = 'cycle' | '7d' | '30d' | 'all';

export const USAGE_WINDOWS: readonly UsageWindow[] = [
  'cycle',
  '7d',
  '30d',
  'all',
];

export const DEFAULT_USAGE_WINDOW: UsageWindow = '30d';

/**
 * Where a window starts: midnight `days - 1` days before today, so each day
 * of the chart is whole, or the billing period's start. Undefined reads from
 * the routine's creation; null waits for the billing period.
 */
export function windowStart(
  window: UsageWindow,
  now: Date,
  periodStart: string | undefined
): string | undefined | null {
  if (window === 'all') return undefined;
  if (window === 'cycle') return periodStart ?? null;
  const days = window === '7d' ? 7 : 30;
  return addDays(startOfDay(now), 1 - days).toISOString();
}

/** The share of the monthly allowance `micros` of counted cost is, in percent. */
export function allowancePercent(
  micros: number,
  unit: Extract<UsageUnit, { kind: 'allowance' }>
): number {
  return (micros / (unit.includedCents * 10_000)) * 100;
}

function decimals(value: number, digits: number, locale: string): string {
  return new Intl.NumberFormat(locale, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(value);
}

/**
 * A share in percent, as precise as it needs to be to say something:
 * <0.01%, 0.28%, 6.4%, 72%.
 */
export function formatPercent(percent: number, locale = 'en-US'): string {
  if (percent <= 0) return `${decimals(0, 0, locale)}%`;
  if (percent < 0.01) return `<${decimals(0.01, 2, locale)}%`;
  if (percent < 1) return `${decimals(percent, 2, locale)}%`;
  if (percent < 10) return `${decimals(percent, 1, locale)}%`;
  return `${decimals(Math.round(percent), 0, locale)}%`;
}

/** A token count in a few characters: 940, 2.9k, 118k, 1.42M. */
export function formatTokens(tokens: number, locale = 'en-US'): string {
  if (tokens < 1_000) return decimals(Math.round(tokens), 0, locale);
  if (tokens < 100_000) return `${decimals(tokens / 1_000, 1, locale)}k`;
  if (tokens < 1_000_000)
    return `${decimals(Math.round(tokens / 1_000), 0, locale)}k`;
  if (tokens < 10_000_000) return `${decimals(tokens / 1_000_000, 2, locale)}M`;
  return `${decimals(tokens / 1_000_000, 1, locale)}M`;
}

/** Tokens sent to the model, cached ones included. */
export function tokensIn(totals: UsageTotals): number {
  return totals.inputTokens + totals.cacheReadTokens + totals.cacheWriteTokens;
}

export function totalTokens(totals: UsageTotals): number {
  return tokensIn(totals) + totals.outputTokens;
}

/** What `totals` spent, as a share of the allowance or as tokens. */
export function usageText(
  totals: UsageTotals,
  unit: UsageUnit,
  locale = 'en-US'
): string {
  if (unit.kind === 'tokens') return formatTokens(totalTokens(totals), locale);
  return formatPercent(
    allowancePercent(totals.countedCostMicros, unit),
    locale
  );
}

/** What `totals` spent, for the bar of a chart in `unit`. */
export function usageAmount(totals: UsageTotals, unit: UsageUnit): number {
  if (unit.kind === 'tokens') return totalTokens(totals);
  return allowancePercent(totals.countedCostMicros, unit);
}

/**
 * `part` of `whole` in percent, measured as `unit` reads usage, so a share
 * agrees with the amounts beside it; by tokens when nothing counted.
 */
export function shareOf(
  part: UsageTotals,
  whole: UsageTotals,
  unit: UsageUnit
): number {
  const amount = usageAmount(whole, unit);
  if (amount > 0) return (usageAmount(part, unit) / amount) * 100;
  const tokens = totalTokens(whole);
  return tokens > 0 ? (totalTokens(part) / tokens) * 100 : 0;
}

/** Sorts heaviest first, as `unit` reads usage; by cost between equals. */
export function heavierFirst(
  a: UsageTotals,
  b: UsageTotals,
  unit: UsageUnit
): number {
  return (
    usageAmount(b, unit) - usageAmount(a, unit) || b.costMicros - a.costMicros
  );
}

export const NO_USAGE: UsageTotals = {
  calls: 0,
  costMicros: 0,
  countedCostMicros: 0,
  ownKeyCostMicros: 0,
  unpricedCalls: 0,
  inputTokens: 0,
  outputTokens: 0,
  cacheReadTokens: 0,
  cacheWriteTokens: 0,
};

export function addTotals(a: UsageTotals, b: UsageTotals): UsageTotals {
  return {
    calls: a.calls + b.calls,
    costMicros: a.costMicros + b.costMicros,
    countedCostMicros: a.countedCostMicros + b.countedCostMicros,
    ownKeyCostMicros: a.ownKeyCostMicros + b.ownKeyCostMicros,
    unpricedCalls: a.unpricedCalls + b.unpricedCalls,
    inputTokens: a.inputTokens + b.inputTokens,
    outputTokens: a.outputTokens + b.outputTokens,
    cacheReadTokens: a.cacheReadTokens + b.cacheReadTokens,
    cacheWriteTokens: a.cacheWriteTokens + b.cacheWriteTokens,
  };
}

function sumTotals(rows: readonly UsageTotals[]): UsageTotals {
  return rows.reduce(addTotals, NO_USAGE);
}

function subtractTotals(a: UsageTotals, b: UsageTotals): UsageTotals {
  return {
    calls: a.calls - b.calls,
    costMicros: a.costMicros - b.costMicros,
    countedCostMicros: a.countedCostMicros - b.countedCostMicros,
    ownKeyCostMicros: a.ownKeyCostMicros - b.ownKeyCostMicros,
    unpricedCalls: a.unpricedCalls - b.unpricedCalls,
    inputTokens: a.inputTokens - b.inputTokens,
    outputTokens: a.outputTokens - b.outputTokens,
    cacheReadTokens: a.cacheReadTokens - b.cacheReadTokens,
    cacheWriteTokens: a.cacheWriteTokens - b.cacheWriteTokens,
  };
}

/**
 * The feature Macro's rewrites of a routine's code for a new SDK are
 * recorded under (source `sdk_upgrade`). They are never billed (D4), so no
 * total counts them, in tokens either; they show apart as not counted.
 */
const UPGRADE_FEATURE = 'routine_code_upgrade';

function isUpgrade(row: { source: UsageSource }): boolean {
  return row.source === 'sdk_upgrade';
}

/** What a group of usage rows is: a step of the routine, or what it created. */
export type StepLabel =
  | { kind: 'code'; index: number; title?: string }
  | { kind: 'askAi'; index?: number; title?: string }
  | { kind: 'condition' }
  | { kind: 'upgrade' }
  | { kind: 'created'; routines: number };

export type StepRow = {
  key: string;
  label: StepLabel;
  /**
   * Runs with at least one of these calls; unknown for rows over several
   * steps, since the summary counts runs per step and one run can make
   * calls in several.
   */
  runs?: number;
  totals: UsageTotals;
};

/** The routine's one Ask AI step, which Ask AI usage belongs to. */
function askAiStep(
  steps: readonly StepDraft[] | undefined
): { index: number; title?: string } | undefined {
  const agents = (steps ?? []).flatMap((step, index) =>
    step.kind === 'agent' ? [{ step, index }] : []
  );
  const [only] = agents;
  if (agents.length !== 1 || !only) return undefined;
  const title = only.step.instructions.trim().split('\n')[0]?.trim();
  return { index: only.index, title: title || undefined };
}

function ownStepLabel(
  source: UsageSource,
  step: number | null | undefined,
  steps: readonly StepDraft[] | undefined
): StepLabel {
  return match(source)
    .returnType<StepLabel>()
    .with('ask_ai', () => ({ kind: 'askAi', ...askAiStep(steps) }))
    .with('condition', () => ({ kind: 'condition' }))
    .with('sdk_upgrade', () => ({ kind: 'upgrade' }))
    .with('code', () => {
      const planned = step == null ? undefined : steps?.[step];
      return {
        kind: 'code',
        index: step ?? -1,
        title: planned?.kind === 'code' ? planned.title.trim() : undefined,
      };
    })
    .exhaustive(() => ({ kind: 'code', index: step ?? -1 }));
}

/**
 * The summary's "By step" rows: the routine's own steps in order, what the
 * routines it created spent as one row, then the code rewrites, which no
 * total counts, as one row apart.
 */
export function stepRows(
  summary: Pick<RoutineUsageSummary, 'steps'>,
  routineId: string,
  steps: readonly StepDraft[] | undefined
): StepRow[] {
  const own = summary.steps.filter(
    (row) => row.routineId === routineId && !isUpgrade(row)
  );
  const created = summary.steps.filter(
    (row) => row.routineId !== routineId && !isUpgrade(row)
  );
  const upgrades = summary.steps.filter(isUpgrade);
  const rows: StepRow[] = own.map((row) => ({
    key: `${row.source}:${row.step ?? ''}`,
    label: ownStepLabel(row.source, row.step, steps),
    runs: row.runs,
    totals: row,
  }));
  if (created.length > 0) rows.push(createdRow(created));
  // Every rewrite, its own and its created routines', in one row apart.
  if (upgrades.length > 0)
    rows.push({
      key: 'upgrade',
      label: { kind: 'upgrade' },
      totals: sumTotals(upgrades),
    });
  return rows;
}

function createdRow(created: readonly StepUsage[]): StepRow {

  return {
    key: 'created',
    label: {
      kind: 'created',
      routines: new Set(created.map((row) => row.routineId)).size,
    },
    totals: sumTotals(created),
  };
}

/** The feature web searches are recorded under; they read as their own row. */
const WEB_SEARCH = 'web_search';

export type ModelRow = {
  /** A model id, or null for web searches. */
  model: string | null;
  totals: UsageTotals;
};

/**
 * The summary's "By model" rows, heaviest first as `unit` reads usage, with
 * web searches apart and code rewrites left out, as from every total.
 */
export function modelRows(
  models: readonly Pick<ModelUsage, 'model' | 'feature' | keyof UsageTotals>[],
  unit: UsageUnit
): ModelRow[] {
  const byModel = new Map<string | null, UsageTotals>();
  for (const row of models) {
    if (row.feature === UPGRADE_FEATURE) continue;
    const key = row.feature === WEB_SEARCH ? null : row.model;
    byModel.set(key, addTotals(byModel.get(key) ?? NO_USAGE, row));
  }
  return [...byModel.entries()]
    .map(([model, totals]) => ({ model, totals }))
    .sort((a, b) => heavierFirst(a.totals, b.totals, unit));
}

/** The chart's series, in the order they stack from the axis. */
export type DaySeries = 'askAi' | 'code' | 'condition' | 'created';

export const DAY_SERIES: readonly DaySeries[] = [
  'askAi',
  'code',
  'condition',
  'created',
];

function daySeries(row: Pick<DayUsage, 'direct' | 'source'>): DaySeries | null {
  // No total counts a rewrite, a created routine's included.
  if (isUpgrade(row)) return null;
  if (!row.direct) return 'created';
  return match(row.source)
    .returnType<DaySeries | null>()
    .with('ask_ai', () => 'askAi')
    .with('code', () => 'code')
    .with('condition', () => 'condition')
    .with('sdk_upgrade', () => null)
    .exhaustive(() => null);
}

export type ChartDay = {
  /** `yyyy-MM-dd` in the viewer's time zone. */
  day: string;
  date: Date;
  /** The last day it covers: `date` itself, unless it is a bar of days. */
  end: Date;
  usage: Record<DaySeries, UsageTotals>;
  runs: number;
};

function emptyDay(date: Date): ChartDay {
  return {
    day: format(date, 'yyyy-MM-dd'),
    date,
    end: date,
    usage: {
      askAi: NO_USAGE,
      code: NO_USAGE,
      condition: NO_USAGE,
      created: NO_USAGE,
    },
    runs: 0,
  };
}

function seriesTotal(days: readonly ChartDay[], series: DaySeries) {
  return days.reduce<UsageTotals>(
    (sum, day) => addTotals(sum, day.usage[series]),
    NO_USAGE
  );
}

/** Most bars the chart draws; more would leave a phone's bars no width. */
const MAX_CHART_BARS = 31;

/**
 * The chart's bars: a day each, or for a longer window whole weeks each,
 * as few as keep it at 31 bars or under. The last bar can be shorter.
 */
export function chartBars(days: readonly ChartDay[]): {
  bars: ChartDay[];
  /** Days per bar. */
  span: number;
} {
  if (days.length <= MAX_CHART_BARS) return { bars: [...days], span: 1 };
  const span = 7 * Math.ceil(days.length / (7 * MAX_CHART_BARS));
  const bars: ChartDay[] = [];
  for (let start = 0; start < days.length; start += span) {
    const group = days.slice(start, start + span);
    const [first] = group;
    if (!first) continue;
    bars.push({
      day: first.day,
      date: first.date,
      end: group.at(-1)?.date ?? first.date,
      usage: {
        askAi: seriesTotal(group, 'askAi'),
        code: seriesTotal(group, 'code'),
        condition: seriesTotal(group, 'condition'),
        created: seriesTotal(group, 'created'),
      },
      runs: group.reduce((sum, day) => sum + day.runs, 0),
    });
  }
  return { bars, span };
}

/**
 * Every day of the summary's window with what each source spent and how
 * many runs started, in the viewer's time zone, which the summary was read
 * in. `records` are the routine's runs.
 */
export function chartDays(
  summary: Pick<RoutineUsageSummary, 'from' | 'to' | 'days'>,
  records: readonly HistoryRecord[]
): ChartDay[] {
  const from = new Date(summary.from);
  const to = new Date(summary.to);
  if (!(from < to)) return [];
  const days = eachDayOfInterval({
    start: startOfDay(from),
    end: new Date(to.getTime() - 1),
  }).map(emptyDay);
  const byDay = new Map(days.map((day) => [day.day, day]));

  for (const row of summary.days) {
    const series = daySeries(row);
    const day = byDay.get(row.day);
    if (!series || !day) continue;
    day.usage[series] = addTotals(day.usage[series], row);
  }
  for (const record of records) {
    const started = record.startedAt ? new Date(record.startedAt) : undefined;
    if (!started || started < from || started >= to) continue;
    const day = byDay.get(format(started, 'yyyy-MM-dd'));
    if (day) day.runs += 1;
  }
  return days;
}

/** How the window's runs ended, by the runs list's filters. */
export function windowRuns(
  records: readonly HistoryRecord[],
  from: string,
  to: string
): Record<RunFilter, number> {
  const start = new Date(from);
  const end = new Date(to);
  const inWindow = records.filter((record) => {
    const started = record.startedAt ? new Date(record.startedAt) : undefined;
    return started !== undefined && started >= start && started < end;
  });
  const count = (filter: RunFilter) =>
    inWindow.filter((record) => matchesFilter(record, filter)).length;
  return {
    all: inWindow.length,
    acted: count('acted'),
    failed: count('failed'),
    skipped: count('skipped'),
  };
}

/**
 * What counts in the summary's total: everything but code rewrites for a new
 * SDK, which are never billed (D4) but still carry tokens.
 */
export function billedTotal(
  summary: Pick<RoutineUsageSummary, 'total' | 'steps'>
): UsageTotals {
  return subtractTotals(
    summary.total,
    sumTotals(summary.steps.filter(isUpgrade))
  );
}

/** Heavy runs the summary lists. */
const HEAVIEST_SHOWN = 5;

/**
 * The heaviest of the runs the server sent, as `unit` reads usage: it sends
 * them dearest first, which on a plan that reads tokens isn't the order the
 * amounts beside them read.
 */
export function heaviestRuns<T extends UsageTotals>(
  runs: readonly T[],
  unit: UsageUnit
): T[] {
  return [...runs]
    .sort((a, b) => heavierFirst(a, b, unit))
    .slice(0, HEAVIEST_SHOWN);
}

/**
 * What each routine in the summary spent, without its code rewrites: the
 * server's per-routine rows count them.
 */
export function billedRoutines(
  summary: Pick<RoutineUsageSummary, 'routines' | 'steps'>
): { routineId: string; totals: UsageTotals }[] {
  return summary.routines.map((routine) => ({
    routineId: routine.routineId,
    totals: subtractTotals(
      routine,
      sumTotals(
        summary.steps.filter(
          (row) => row.routineId === routine.routineId && isUpgrade(row)
        )
      )
    ),
  }));
}

/** The routine's own counted spend: everything but what it created. */
export function directTotals(
  summary: Pick<RoutineUsageSummary, 'routines' | 'steps'>,
  routineId: string
): UsageTotals {
  return (
    billedRoutines(summary).find((routine) => routine.routineId === routineId)
      ?.totals ?? NO_USAGE
  );
}

/** What the routines it created spent, counted, heaviest first by `unit`. */
export function createdTotals(
  summary: Pick<RoutineUsageSummary, 'routines' | 'steps'>,
  routineId: string,
  unit: UsageUnit
): { routineId: string; totals: UsageTotals }[] {
  return billedRoutines(summary)
    .filter((routine) => routine.routineId !== routineId)
    .sort((a, b) => heavierFirst(a.totals, b.totals, unit));
}

/** What a run counted: its total without the code rewrites made in it. */
export function runBilledTotal(
  run: Pick<RunUsage, 'total' | 'parts'>
): UsageTotals {
  return subtractTotals(run.total, sumTotals(run.parts.filter(isUpgrade)));
}

/** One step of a run's usage, as its popover lists them. */
export type RunStepRow = {
  key: string;
  label: StepLabel;
  /** The models it used, dearest first. */
  models: string[];
  totals: UsageTotals;
};

function groupParts<K>(
  parts: readonly RunUsagePart[],
  keyOf: (part: RunUsagePart) => K
): Map<K, RunUsagePart[]> {
  const groups = new Map<K, RunUsagePart[]>();
  for (const part of parts) {
    const key = keyOf(part);
    groups.set(key, [...(groups.get(key) ?? []), part]);
  }
  return groups;
}

/** A run's usage by step, in step order, with what each step's calls used. */
export function runStepRows(
  run: Pick<RunUsage, 'parts'>,
  steps: readonly StepDraft[] | undefined
): RunStepRow[] {
  const groups = groupParts(
    run.parts,
    (part) => `${part.source}:${part.step ?? ''}`
  );
  return [...groups.values()]
    .flatMap((parts) => {
      const [first] = parts;
      if (!first) return [];
      // Parts come dearest first, so the models do too.
      const models = [...new Set(parts.map((part) => part.model))];
      return [
        {
          key: `${first.source}:${first.step ?? ''}`,
          label: ownStepLabel(first.source, first.step, steps),
          models,
          totals: sumTotals(parts),
        },
      ];
    })
    .sort((a, b) => stepOrder(a.label) - stepOrder(b.label));
}

/** Where a step's row sorts: the condition first, the steps in order, upgrades last. */
function stepOrder(label: StepLabel): number {
  return match(label)
    .with({ kind: 'condition' }, () => -1)
    .with({ kind: 'code' }, ({ index }) => index)
    .with({ kind: 'askAi' }, ({ index }) => index ?? 1_000)
    .with({ kind: 'upgrade' }, () => 2_000)
    .with({ kind: 'created' }, () => 3_000)
    .exhaustive();
}

/** A run's usage by model, heaviest first as `unit` reads usage. */
export function runModelRows(
  run: Pick<RunUsage, 'parts'>,
  unit: UsageUnit
): ModelRow[] {
  return modelRows(run.parts, unit);
}

/**
 * Whether a summary's totals are a lower bound of its window: it read only
 * part of what the routines it created spent, or it starts later than asked.
 */
export function lowerBound(
  summary: Pick<RoutineUsageSummary, 'partial' | 'shortened'>
): boolean {
  return summary.partial || summary.shortened;
}

/** The runs whose usage the summary leaves out of its total: they used none. */
export function hasUsage(totals: UsageTotals): boolean {
  return totals.calls > 0;
}
