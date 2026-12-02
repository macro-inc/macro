import { formatLocale, t } from '@app/lib/i18n';
import type { UsageTotals } from '@service-scheduled-action/generated/schemas';
import { cn, Tooltip } from '@ui';
import { createMemo, For, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import {
  addTotals,
  type ChartDay,
  chartBars,
  DAY_SERIES,
  type DaySeries,
  hasUsage,
  NO_USAGE,
  type UsageUnit,
  usageAmount,
} from '../core/usage';
import { shortDay, shortDays, usageShort } from './usage-text';

function seriesLabel(series: DaySeries): string {
  return match(series)
    .with('askAi', () => t('routineUsage.seriesAskAi'))
    .with('code', () => t('routineUsage.seriesCode'))
    .with('condition', () => t('routineUsage.seriesCondition'))
    .with('created', () => t('routineUsage.seriesCreated'))
    .exhaustive();
}

function SeriesSwatch(props: {
  series: DaySeries;
  class?: string;
  style?: JSX.CSSProperties;
}) {
  return (
    <span
      aria-hidden="true"
      style={props.style}
      class={cn(
        props.series === 'askAi' && 'bg-accent',
        props.series === 'code' && 'bg-accent/45',
        props.series === 'condition' && 'bg-ink-muted',
        props.series === 'created' && 'bg-ink-extra-muted/70',
        props.class
      )}
    />
  );
}

/** The widest a bar is drawn, gap included, in pixels. */
const MAX_DAY_WIDTH = 28;

function dayTotal(day: ChartDay): UsageTotals {
  return DAY_SERIES.reduce(
    (total, series) => addTotals(total, day.usage[series]),
    NO_USAGE
  );
}

/**
 * What the routine spent each day of the window, stacked by source, over
 * the runs that started that day; a long window's bars are weeks.
 */
export function UsageChart(props: { days: ChartDay[]; unit: UsageUnit }) {
  const chart = createMemo(() => chartBars(props.days));
  const bars = () => chart().bars;
  const weeks = () => chart().span / 7;
  const totals = () =>
    DAY_SERIES.map((series) => ({
      series,
      total: props.days.reduce(
        (sum, day) => addTotals(sum, day.usage[series]),
        NO_USAGE
      ),
    })).filter(({ total }) => hasUsage(total));
  const peak = () =>
    Math.max(0, ...bars().map((day) => usageAmount(dayTotal(day), props.unit)));
  const peakRuns = () => Math.max(1, ...bars().map((day) => day.runs));
  const share = (amount: number) =>
    peak() > 0 ? `${(amount / peak()) * 100}%` : '0%';
  const peakLabel = () => {
    const max = peak();
    if (props.unit.kind === 'tokens')
      return new Intl.NumberFormat(formatLocale(), {
        notation: 'compact',
      }).format(max);
    return `${new Intl.NumberFormat(formatLocale(), {
      maximumFractionDigits: max < 1 ? 2 : 1,
    }).format(max)}%`;
  };
  const first = () => bars()[0];
  const last = () => bars().at(-1);
  // A bar is at most this wide, so a routine a few days old doesn't draw
  // its first days as slabs across the whole chart.
  const barsWidth = () => `${bars().length * MAX_DAY_WIDTH}px`;
  return (
    <figure class="grid min-w-0 gap-3">
      <figcaption class="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1">
        <span class="text-sm text-ink-muted">
          {chart().span === 1
            ? t('routineUsage.chartTitle')
            : t('routineUsage.chartTitleWeeks', { count: weeks() })}
        </span>
        <ul class="flex flex-wrap gap-x-4 gap-y-1 text-xs text-ink-muted">
          <For each={totals()}>
            {(entry) => (
              <li class="inline-flex items-center gap-1.5">
                <SeriesSwatch series={entry.series} class="size-2 rounded-xs" />
                {seriesLabel(entry.series)}{' '}
                <span class="tabular-nums">
                  {usageShort(entry.total, props.unit)}
                </span>
              </li>
            )}
          </For>
        </ul>
      </figcaption>
      <div class="flex gap-x-3">
        <ol
          aria-label={
            chart().span === 1
              ? t('routineUsage.chartLabel')
              : t('routineUsage.chartLabelWeeks', { count: weeks() })
          }
          class="flex h-36 min-w-0 flex-1 items-stretch gap-[3px]"
          style={{ 'max-width': barsWidth() }}
        >
          <For each={bars()}>
            {(day) => {
              const total = () => dayTotal(day);
              const detail = () =>
                t('routineUsage.dayDetail', {
                  date: shortDays(day.date, day.end),
                  usage: usageShort(total(), props.unit),
                  count: day.runs,
                });
              return (
                <li class="flex min-w-0 flex-1 flex-col">
                  <Tooltip
                    label={detail()}
                    class="flex min-h-0 flex-1 items-stretch"
                  >
                    <span class="flex min-w-0 flex-1 flex-col">
                      <span class="sr-only">{detail()}</span>
                      {/* Usage stacks up from the axis. */}
                      <span
                        aria-hidden="true"
                        class="flex flex-[4] flex-col-reverse overflow-hidden"
                      >
                        <For each={DAY_SERIES}>
                          {(series) => (
                            <SeriesSwatch
                              series={series}
                              class="w-full shrink-0 first:rounded-b-[1px] last:rounded-t-[1px]"
                              style={{
                                height: share(
                                  usageAmount(day.usage[series], props.unit)
                                ),
                              }}
                            />
                          )}
                        </For>
                      </span>
                      <span
                        aria-hidden="true"
                        class="mt-0.5 h-px w-full bg-edge-muted"
                      />
                      {/* Runs hang below it. */}
                      <span aria-hidden="true" class="flex flex-1 flex-col">
                        <span
                          class="mt-0.5 w-full rounded-b-[1px] bg-ink/15"
                          style={{
                            height: `${(day.runs / peakRuns()) * 100}%`,
                          }}
                        />
                      </span>
                    </span>
                  </Tooltip>
                </li>
              );
            }}
          </For>
        </ol>
        <div
          aria-hidden="true"
          class="flex h-36 shrink-0 flex-col text-xs tabular-nums text-ink-muted"
        >
          <span class="flex-[4] leading-none">{peakLabel()}</span>
          <span class="flex flex-1 flex-col leading-none">
            <span class="-mt-1.5">0</span>
            <span class="mt-1">{t('routineUsage.chartRuns')}</span>
          </span>
        </div>
      </div>
      <Show when={first()}>
        {(start) => (
          <div
            aria-hidden="true"
            class="flex justify-between gap-x-3 whitespace-nowrap text-xs text-ink-muted"
            // A chart of a day or two is narrower than its two dates: they
            // keep their own width rather than run into each other.
            style={{
              'max-width': `min(${barsWidth()}, calc(100% - 2.5rem))`,
              'min-width': 'max-content',
            }}
          >
            <span>{shortDay(start().date)}</span>
            <Show
              when={last()?.end.getTime() !== start().date.getTime() && last()}
            >
              {(end) => <span>{shortDay(end().end)}</span>}
            </Show>
          </div>
        )}
      </Show>
    </figure>
  );
}
