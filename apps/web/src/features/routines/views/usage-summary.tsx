import { formatLocale, t } from '@app/lib/i18n';
import type {
  RoutineUsageSummary,
  RunTotal,
  UsageTotals,
} from '@service-scheduled-action/generated/schemas';
import { Tabs } from '@ui';
import { createSignal, For, type JSX, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { UsageChart } from '../components/usage-chart';
import {
  StepUsageHead,
  StepUsageRow,
  UsageListRow,
  UsageSection,
  UsageStat,
} from '../components/usage-summary';
import {
  atLeast,
  modelName,
  rangeText,
  stepLabelKind,
  stepLabelName,
  tokens,
  tokensInOut,
  usageShort,
} from '../components/usage-text';
import type { UsageRead } from '../context/usage';
import type { HistoryRecord } from '../core/history';
import type { StepDraft } from '../core/routine-steps';
import {
  addTotals,
  billedTotal,
  chartDays,
  createdTotals,
  directTotals,
  hasUsage,
  heaviestRuns,
  lowerBound,
  modelRows,
  NO_USAGE,
  shareOf,
  stepRows,
  tokensIn,
  totalTokens,
  USAGE_WINDOWS,
  type UsageUnit,
  type UsageWindow,
  windowRuns,
} from '../core/usage';

/** Created routines listed before "N more". */
const CREATED_SHOWN = 3;

/** A routine this one's runs created, as the summary names it. */
export type CreatedRoutineInfo = {
  id: string;
  name: string;
  /** When it runs, e.g. "Daily 9 AM". */
  detail?: string;
};

type UsageSummaryProps = {
  unit: UsageUnit | undefined;
  read: UsageRead<RoutineUsageSummary>;
  window: UsageWindow;
  onWindow: (window: UsageWindow) => void;
  routineId: string;
  /** The routine's steps now, which name the step rows. */
  steps?: StepDraft[];
  /** The routine's runs, for run counts by day and outcome. */
  records: readonly HistoryRecord[];
  /** The routines its runs created that still exist. */
  created: readonly CreatedRoutineInfo[];
  onOpenRoutine?: (id: string) => void;
  /** One of the heaviest runs, which opens it. */
  runRow: (run: RunTotal, usage: string) => JSX.Element;
};

/** A window's name, as the runs list's summary row says it. */
export function windowLabel(window: UsageWindow): string {
  return match(window)
    .with('cycle', () => t('routineUsage.windowCycle'))
    .with('7d', () => t('routineUsage.window7d'))
    .with('30d', () => t('routineUsage.window30d'))
    .with('all', () => t('routineUsage.windowAll'))
    .exhaustive();
}

/** The window switch's labels, shorter than the windows' names. */
function windowTabLabel(window: UsageWindow): string {
  return match(window)
    .with('cycle', () => t('routineUsage.windowCycle'))
    .with('7d', () => t('routineUsage.window7dShort'))
    .with('30d', () => t('routineUsage.window30dShort'))
    .with('all', () => t('routineUsage.windowAll'))
    .exhaustive();
}

const WINDOW_OPTIONS = USAGE_WINDOWS.map((window) => ({
  value: window,
  get label() {
    return windowTabLabel(window);
  },
}));

/** `totals` spread over `count` runs. */
function perRun(totals: UsageTotals, count: number): UsageTotals | undefined {
  if (count <= 0) return undefined;
  const each = (value: number) => value / count;
  return {
    calls: each(totals.calls),
    costMicros: each(totals.costMicros),
    countedCostMicros: each(totals.countedCostMicros),
    ownKeyCostMicros: each(totals.ownKeyCostMicros),
    unpricedCalls: each(totals.unpricedCalls),
    inputTokens: each(totals.inputTokens),
    outputTokens: each(totals.outputTokens),
    cacheReadTokens: each(totals.cacheReadTokens),
    cacheWriteTokens: each(totals.cacheWriteTokens),
  };
}

function count(value: number): string {
  return new Intl.NumberFormat(formatLocale()).format(value);
}

/**
 * What a routine and the routines it created spent on AI over a window: in
 * all, by day, step and model, and its heaviest runs.
 */
export function UsageSummary(props: UsageSummaryProps) {
  return (
    <div class="@container/usage mx-auto grid w-full max-w-[56rem] gap-6 px-6 pb-10 pt-6 @max-[560px]/usage:px-4">
      <header class="grid gap-1">
        <div class="flex flex-wrap items-center justify-between gap-3">
          {/* Takes focus when the summary replaces what had it. */}
          <h2
            tabIndex={-1}
            data-usage-summary-heading
            class="text-2xl font-semibold text-ink outline-none"
          >
            {t('routineUsage.summary')}
          </h2>
          <Tabs
            aria-label={t('routineUsage.windowsLabel')}
            variant="grouped"
            size="sm"
            touch="segmented"
            class="@max-[560px]/usage:w-full"
            fullWidth={false}
            value={props.window}
            onChange={props.onWindow}
            options={WINDOW_OPTIONS}
          />
        </div>
        <Show when={props.read.status === 'ready' && props.read.value}>
          {(summary) => (
            <p class="text-sm text-ink-muted">
              <span class="@max-[560px]/usage:hidden">
                {t('routineUsage.rangeDetail', {
                  range: rangeText(summary().from, summary().to),
                })}
              </span>
              <span class="hidden @max-[560px]/usage:inline">
                {t('routineUsage.rangeDetailShort', {
                  range: rangeText(summary().from, summary().to),
                })}
              </span>
            </p>
          )}
        </Show>
      </header>
      <Switch>
        <Match when={props.read.status === 'unavailable'}>
          <p role="status" class="py-10 text-center text-sm text-ink-muted">
            {t('routineUsage.unavailable')}
          </p>
        </Match>
        <Match
          when={
            props.unit &&
            props.read.status === 'ready' && {
              unit: props.unit,
              summary: props.read.value,
            }
          }
        >
          {(ready) => (
            <SummaryBody
              {...props}
              unit={ready().unit}
              summary={ready().summary}
            />
          )}
        </Match>
        <Match when={true}>
          <p role="status" class="py-10 text-center text-sm text-ink-muted">
            {t('routineUsage.loading')}
          </p>
        </Match>
      </Switch>
    </div>
  );
}

function SummaryBody(
  props: UsageSummaryProps & { unit: UsageUnit; summary: RoutineUsageSummary }
) {
  const total = () => billedTotal(props.summary);
  const runs = () =>
    windowRuns(props.records, props.summary.from, props.summary.to);
  const created = () =>
    createdTotals(props.summary, props.routineId, props.unit);
  const createdTotal = () =>
    created().reduce<UsageTotals>(
      (sum, routine) => addTotals(sum, routine.totals),
      NO_USAGE
    );
  const short = (totals: UsageTotals) => usageShort(totals, props.unit);
  const steps = () => stepRows(props.summary, props.routineId, props.steps);
  const models = () => modelRows(props.summary.models, props.unit);
  const routineTotal = () =>
    addTotals(directTotals(props.summary, props.routineId), createdTotal());
  return (
    <Show
      when={hasUsage(props.summary.total)}
      fallback={
        <p role="status" class="py-10 text-center text-sm text-ink-muted">
          {t('routineUsage.none')}
        </p>
      }
    >
      <Show when={props.summary.shortened}>
        <p class="text-xs text-ink-muted">
          {t('routineUsage.shortened', {
            date: new Intl.DateTimeFormat(formatLocale(), {
              dateStyle: 'medium',
            }).format(new Date(props.summary.from)),
          })}
        </p>
      </Show>
      <Show when={props.summary.partial}>
        <p class="text-xs text-ink-muted">{t('routineUsage.summaryPartial')}</p>
      </Show>
      <dl class="grid grid-cols-4 border-y border-edge-muted @max-[560px]/usage:grid-cols-2 @max-[560px]/usage:border-t-0">
        <UsageStat
          label={t('routineUsage.totalUsage')}
          value={atLeast(short(total()), lowerBound(props.summary))}
        >
          <Show when={props.unit.kind === 'allowance'}>
            {t('routineUsage.ofMonthlyAllowance')}
            <br />
          </Show>
          {t('routineUsage.tokensInOut', {
            tokensIn: tokens(tokensIn(total())),
            tokensOut: tokens(total().outputTokens),
          })}
        </UsageStat>
        <UsageStat label={t('routineUsage.runs')} value={count(runs().all)}>
          {t('routineUsage.actedFailed', {
            acted: count(runs().acted),
            failed: count(runs().failed),
          })}
          <br />
          {t('routineUsage.skippedCount', { count: runs().skipped })}
        </UsageStat>
        <UsageStat
          label={t('routineUsage.totalPerActedRun')}
          value={(() => {
            const each = perRun(total(), runs().acted);
            return each ? short(each) : '–';
          })()}
        >
          <Show when={perRun(total(), runs().all)}>
            {(each) =>
              t('routineUsage.totalPerRun', { amount: short(each()) })
            }
          </Show>
        </UsageStat>
        <UsageStat
          label={t('routineUsage.createdRoutines')}
          value={count(
            new Set([
              ...created().map((routine) => routine.routineId),
              ...props.created.map((routine) => routine.id),
            ]).size
          )}
        >
          <Show when={hasUsage(createdTotal())}>
            {t('routineUsage.countedInTotal', {
              amount: atLeast(short(createdTotal()), lowerBound(props.summary)),
            })}
          </Show>
        </UsageStat>
      </dl>
      <UsageChart
        days={chartDays(props.summary, props.records)}
        unit={props.unit}
      />
      <UsageSection
        title={t('routineUsage.byStep')}
        aside={t('routineUsage.shareOfRoutine', {
          amount: short(routineTotal()),
        })}
        head={<StepUsageHead />}
      >
        <For each={steps()}>
          {(row) => (
            <StepUsageRow
              name={stepLabelName(row.label)}
              kind={stepLabelKind(row.label, row.totals)}
              runs={row.runs}
              avgTokens={
                row.runs ? tokens(totalTokens(row.totals) / row.runs) : '–'
              }
              // A rewrite counts in no total, so it has no usage or share.
              usage={row.label.kind === 'upgrade' ? '–' : short(row.totals)}
              share={
                row.label.kind === 'upgrade'
                  ? undefined
                  : shareOf(row.totals, routineTotal(), props.unit)
              }
              muted={row.label.kind === 'upgrade'}
            />
          )}
        </For>
      </UsageSection>
      <div class="grid grid-cols-2 gap-x-10 gap-y-6 @max-[560px]/usage:grid-cols-1">
        <UsageSection
          title={t('routineUsage.byModel')}
          aside={t('routineUsage.columnUsage')}
        >
          <For each={models()}>
            {(row) => (
              <UsageListRow
                name={modelName(row.model)}
                detail={
                  row.model === null
                    ? t('routineUsage.searches', { count: row.totals.calls })
                    : [
                        tokensInOut(row.totals),
                        row.totals.cacheReadTokens > 0
                          ? t('routineUsage.modelCached', {
                              tokens: tokens(row.totals.cacheReadTokens),
                            })
                          : undefined,
                      ]
                        .filter(Boolean)
                        .join(' · ')
                }
                usage={short(row.totals)}
                share={shareOf(row.totals, total(), props.unit)}
              />
            )}
          </For>
        </UsageSection>
        <Show when={created().length > 0 || props.created.length > 0}>
          <CreatedRoutines {...props} />
        </Show>
      </div>
      <Show when={props.summary.runs.length > 0}>
        <UsageSection title={t('routineUsage.heaviestRuns')}>
          <For each={heaviestRuns(props.summary.runs, props.unit)}>
            {(run) => props.runRow(run, short(run))}
          </For>
        </UsageSection>
      </Show>
    </Show>
  );
}

/** The routines the runs created, heaviest first, then those that spent nothing. */
function CreatedRoutines(
  props: UsageSummaryProps & { unit: UsageUnit; summary: RoutineUsageSummary }
) {
  const [expanded, setExpanded] = createSignal(false);
  const rows = () => {
    const spent = createdTotals(
      props.summary,
      props.routineId,
      props.unit
    ).map((routine): { id: string; totals: UsageTotals } => ({
      id: routine.routineId,
      totals: routine.totals,
    }));
    const listed = new Set(spent.map((row) => row.id));
    const idle = props.created
      .filter((routine) => !listed.has(routine.id))
      .map((routine) => ({ id: routine.id, totals: NO_USAGE }));
    return [...spent, ...idle];
  };
  const shown = () => (expanded() ? rows() : rows().slice(0, CREATED_SHOWN));
  const rest = () => rows().slice(CREATED_SHOWN);
  const short = (totals: UsageTotals) => usageShort(totals, props.unit);
  return (
    <UsageSection
      title={t('routineUsage.createdRoutines')}
      aside={t('routineUsage.columnUsage')}
    >
      <For each={shown()}>
        {(row) => {
          const routine = () =>
            props.created.find((each) => each.id === row.id);
          // The summary counts runs per step, so a routine's own count
          // isn't known; one with nothing spent says so.
          const detail = () =>
            [
              routine()?.detail,
              hasUsage(row.totals) ? undefined : t('routineUsage.createdNoUsage'),
            ]
              .filter(Boolean)
              .join(' · ');
          return (
            <UsageListRow
              name={routine()?.name || t('routineUsage.createdDeleted')}
              detail={detail()}
              usage={short(row.totals)}
              muted={!routine() || !hasUsage(row.totals)}
              onOpen={
                routine() && props.onOpenRoutine
                  ? () => props.onOpenRoutine?.(row.id)
                  : undefined
              }
            />
          );
        }}
      </For>
      <Show when={!expanded() && rest().length > 0}>
        <li>
          <button
            type="button"
            data-press-surface
            class="-mx-2 grid w-[calc(100%+1rem)] grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 rounded-lg px-2 py-3 text-left text-sm outline-none focus-visible:bg-list-highlighted not-touch:hover:bg-list-hover"
            onClick={() => setExpanded(true)}
          >
            <span class="text-link">
              {t('routineUsage.createdMore', { count: rest().length })}
            </span>
            <span class="font-medium tabular-nums text-ink">
              {short(
                rest().reduce<UsageTotals>(
                  (sum, row) => addTotals(sum, row.totals),
                  NO_USAGE
                )
              )}
            </span>
          </button>
        </li>
      </Show>
    </UsageSection>
  );
}
