import { t } from '@app/lib/i18n';
import ArrowDownRight from '@icon/system/fill/arrow-down-right-fill.svg';
import ArrowUpRight from '@icon/system/fill/arrow-up-right-fill.svg';
import { cn, Card as UiCard } from '@ui';
import { createUniqueId, For, Show } from 'solid-js';
import { readableDate } from '../core/dates';
import { formatNumber, formatValue } from '../core/format';
import type { StatDelta, StatItem, WidgetOf } from '../view';
import { InlineText } from './InlineText';
import { WidgetFrame } from './WidgetFrame';

export type StatsProps = Omit<WidgetOf<'stats'>, 'type'>;

type Tone = 'good' | 'bad' | 'neutral';

/** Whether a change is good news: its direction against the way that is better, up unless it says. */
export function deltaTone(delta: StatDelta): Tone {
  if (delta.value === null || delta.value === 0) return 'neutral';
  const up = delta.value > 0;
  return up === ((delta.better ?? 'up') === 'up') ? 'good' : 'bad';
}

/**
 * A handful of headline numbers, one tile each: the label, the value, how
 * it moved (green when that is good news, red when it is not, by the
 * item's `better`), a sparkline of its recent values and a meter of how far
 * along it is.
 */
export function Stats(props: StatsProps) {
  const count = () => props.items.length;
  return (
    <WidgetFrame kind="stats" title={props.title} summary={props.summary}>
      {/* The grid answers to its card's width, so it sits in a container. */}
      <div class="@container/stats min-w-0">
        <div
          class={cn(
            'grid min-w-0 gap-2',
            // One number is a tile, not a banner.
            count() === 1 && 'max-w-xs grid-cols-1',
            count() === 2 && 'grid-cols-2',
            count() === 3 && 'grid-cols-2 @lg/stats:grid-cols-3',
            count() === 4 && 'grid-cols-2 @2xl/stats:grid-cols-4',
            count() >= 5 && 'grid-cols-2 @lg/stats:grid-cols-3'
          )}
        >
          <For each={props.items}>{(item) => <StatTile item={item} />}</For>
        </div>
      </div>
    </WidgetFrame>
  );
}

function StatTile(props: { item: StatItem }) {
  const labelId = createUniqueId();
  const delta = () => {
    const change = props.item.delta;
    return change && change.value !== null ? change : undefined;
  };
  const trend = () =>
    (props.item.trend ?? []).filter(
      (value): value is number => value !== null && Number.isFinite(value)
    );
  const progress = () => {
    const value = props.item.progress;
    if (value === null || value === undefined || !Number.isFinite(value))
      return undefined;
    return Math.min(1, Math.max(0, value));
  };
  return (
    <UiCard
      variant="filled"
      offset={1}
      role="group"
      aria-labelledby={labelId}
      // Four rows on its neighbours' rows (subgrid), so values line up when
      // a label wraps.
      class="row-span-4 grid grid-rows-subgrid gap-y-0 rounded-lg px-3 py-2.5"
    >
      <div
        id={labelId}
        class="line-clamp-2 text-xs font-medium leading-4 text-ink-muted wrap-break-word"
      >
        <InlineText text={props.item.label} />
      </div>
      <div class="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-0.5 pt-1.5">
        <span class="min-w-0 text-xl font-semibold leading-7 tracking-tight text-ink wrap-break-word">
          {statText(props.item)}
        </span>
        <Show when={delta()}>{(change) => <Delta delta={change()} />}</Show>
      </div>
      <div class="flex min-w-0 flex-col gap-1.5 [&:not(:empty)]:pt-1.5">
        <Show when={trend().length >= 2}>
          <Sparkline
            values={trend()}
            tone={delta() ? deltaTone(delta()!) : 'neutral'}
          />
        </Show>
        <Show when={progress() !== undefined}>
          <Meter
            value={progress()!}
            showValue={!sameShare(props.item.value, progress()!)}
          />
        </Show>
      </div>
      <div class="text-xs leading-4 text-ink-subtle wrap-break-word [&:not(:empty)]:pt-1.5">
        <Show when={props.item.caption}>
          <InlineText text={props.item.caption} />
        </Show>
      </div>
    </UiCard>
  );
}

function Delta(props: { delta: StatDelta }) {
  const tone = () => deltaTone(props.delta);
  const amount = () => props.delta.value ?? 0;
  const text = () => formatNumber(Math.abs(amount()), props.delta.format);
  const label = () =>
    amount() === 0
      ? text()
      : t(amount() > 0 ? 'generativeUi.deltaUp' : 'generativeUi.deltaDown', {
          value: text(),
        });
  return (
    <span
      aria-label={label()}
      class={cn(
        'inline-flex shrink-0 items-center gap-0.5 text-xs font-medium tabular-nums',
        tone() === 'good' && 'text-success-ink',
        tone() === 'bad' && 'text-failure-ink',
        tone() === 'neutral' && 'text-ink-muted'
      )}
    >
      <Show when={amount() > 0}>
        <ArrowUpRight class="size-3" />
      </Show>
      <Show when={amount() < 0}>
        <ArrowDownRight class="size-3" />
      </Show>
      <span aria-hidden="true">{text()}</span>
    </span>
  );
}

const SPARK_WIDTH = 120;
const SPARK_HEIGHT = 28;

/**
 * The recent values as a thin line, the latest one dotted. Its colour says
 * only whether the change is good news, as the delta beside it does.
 */
function Sparkline(props: { values: number[]; tone: Tone }) {
  const geometry = () => {
    const values = props.values;
    const low = Math.min(...values);
    const high = Math.max(...values);
    const span = high - low || 1;
    const inset = 3;
    const points = values.map((value, index) => ({
      x: (index / (values.length - 1)) * SPARK_WIDTH,
      y: inset + (1 - (value - low) / span) * (SPARK_HEIGHT - inset * 2),
    }));
    const line = points
      .map(
        ({ x, y }, index) =>
          `${index === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`
      )
      .join(' ');
    return {
      line,
      area: `${line} L${SPARK_WIDTH},${SPARK_HEIGHT} L0,${SPARK_HEIGHT} Z`,
      last: points[points.length - 1],
    };
  };
  const color = () =>
    props.tone === 'good'
      ? 'var(--color-success)'
      : props.tone === 'bad'
        ? 'var(--color-failure)'
        : 'var(--color-accent)';
  return (
    <div
      class="relative h-7 w-full"
      role="img"
      aria-label={t('generativeUi.trend')}
    >
      <svg
        viewBox={`0 0 ${SPARK_WIDTH} ${SPARK_HEIGHT}`}
        preserveAspectRatio="none"
        class="absolute inset-0 size-full overflow-visible"
        aria-hidden="true"
      >
        <path d={geometry().area} fill={color()} fill-opacity="0.1" />
        <path
          d={geometry().line}
          fill="none"
          stroke={color()}
          stroke-width="1.5"
          stroke-linejoin="round"
          stroke-linecap="round"
          vector-effect="non-scaling-stroke"
        />
      </svg>
      {/* An HTML dot stays round however the line stretches. */}
      <span
        class="absolute size-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full ring-2 ring-surface"
        style={{
          left: `${(geometry().last.x / SPARK_WIDTH) * 100}%`,
          top: `${(geometry().last.y / SPARK_HEIGHT) * 100}%`,
          'background-color': color(),
        }}
      />
    </div>
  );
}

/** How far along, as a filled track. */
/** A tile's value as it reads: by its format, an ISO day as a date. */
function statText(item: StatItem): string {
  if (typeof item.value === 'string') return readableDate(item.value);
  if (typeof item.value === 'number' && !item.format)
    return formatNumber(item.value, undefined, {
      fractionDigits: headlineDigits(item.value),
    });
  return formatValue(item.value, item.format);
}

/**
 * Digits after the point a bare headline number keeps: as many as a reader
 * takes in at a glance (5.25, 50.1, 1,053), never trailing zeros.
 */
function headlineDigits(value: number): number {
  const size = Math.abs(value);
  if (size >= 100) return 0;
  if (size >= 10) return 1;
  return 2;
}

/** The tile's value already says the share the meter shows. */
function sameShare(value: StatItem['value'], progress: number): boolean {
  return Math.abs(shareOf(value) - progress) < 0.01;
}

/** A value as a fraction: a number as it is, "62%" as 0.62. */
function shareOf(value: StatItem['value']): number {
  if (typeof value === 'number') return value;
  if (typeof value === 'string' && value.trim().endsWith('%'))
    return Number.parseFloat(value) / 100;
  return Number.NaN;
}

function Meter(props: { value: number; showValue: boolean }) {
  const percent = () =>
    formatNumber(props.value, { style: 'percent', decimals: 0 });
  return (
    <div class="flex items-center gap-2">
      <div
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(props.value * 100)}
        aria-label={t('generativeUi.progress', { percent: percent() })}
        class="h-1.5 min-w-0 flex-1 overflow-hidden rounded-full bg-accent-bg"
      >
        <div
          class="h-full rounded-full bg-accent transition-[width] duration-500 ease-out motion-reduce:transition-none"
          style={{ width: `${props.value * 100}%` }}
        />
      </div>
      <Show when={props.showValue}>
        <span class="shrink-0 text-xs font-medium tabular-nums text-ink-muted">
          {percent()}
        </span>
      </Show>
    </div>
  );
}
