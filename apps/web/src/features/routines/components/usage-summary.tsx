import { formatLocale, t } from '@app/lib/i18n';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import ChartBarIcon from '@icon/system/regular/chart-bar.svg';
import { cn } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import type { JSX } from 'solid-js';
import { For, Show } from 'solid-js';
import type { RunOutcome } from '../core/step-history';
import { LoadingRunTitle, OutcomeDot } from './run-list-row';

/**
 * The runs list's pinned first row: the routine's usage over the chosen
 * window, which opens the usage summary.
 */
export function UsageSummaryRow(props: {
  window: string;
  /** The window's runs; absent while the summary loads: a line stands in for it. */
  runs?: string;
  usage?: string;
  selected: boolean;
  onSelect: () => void;
  class?: string;
}) {
  return (
    <button
      type="button"
      aria-current={props.selected ? 'true' : undefined}
      data-press-surface
      class={cn(
        'grid w-full grid-cols-[1rem_minmax(0,1fr)_auto_0] items-center gap-x-2.5 gap-y-0.5 rounded-[10px] px-2.5 py-2 text-left touch:min-h-[44px] @max-[720px]/runs:grid-cols-[1rem_minmax(0,1fr)_auto_0.875rem]',
        'outline-none focus-visible:bg-list-highlighted not-touch:hover:bg-list-hover',
        props.selected && 'bg-list-highlighted',
        props.class
      )}
      onClick={() => props.onSelect()}
    >
      <ChartBarIcon class="row-span-2 row-start-1 size-4 text-ink-muted" />
      <span class="min-w-0 truncate text-sm font-medium text-ink">
        {t('routineUsage.summary')}
      </span>
      <span class="whitespace-nowrap text-right text-xs text-ink-muted">
        {props.window}
      </span>
      <span class="col-start-2 row-start-2 min-w-0 truncate text-xs text-ink-muted">
        <Show
          when={props.runs !== undefined}
          fallback={
            <Skeleton.Root
              label={t('routineUsage.loading')}
              class="inline-flex"
            >
              <Skeleton.Line size="xs" width={120} />
            </Skeleton.Root>
          }
        >
          {props.runs}
        </Show>
      </span>
      {/* Narrow panes open the summary in place of the list. */}
      <CaretRightIcon class="col-start-4 row-span-2 row-start-1 hidden size-3.5 text-ink-extra-muted @max-[720px]/runs:block" />
      <span class="col-start-3 row-start-2 whitespace-nowrap text-right text-xs tabular-nums text-ink">
        {props.usage ?? ''}
      </span>
    </button>
  );
}

/** The summary's headline numbers and chart while it loads, at their size. */
export function UsageSummarySkeleton() {
  return (
    <Skeleton.Root label={t('routineUsage.loading')} class="grid gap-6">
      <span class="grid grid-cols-4 border-y border-edge-muted @max-[560px]/usage:grid-cols-2 @max-[560px]/usage:border-t-0">
        <For each={[0, 1, 2, 3]}>
          {() => (
            <span class="grid min-w-0 content-start gap-1 py-3 @min-[561px]/usage:px-4 @min-[561px]/usage:first:pl-0 @max-[560px]/usage:odd:pr-3 @max-[560px]/usage:even:pl-3">
              <Skeleton.Line size="xs" width="1/2" />
              <Skeleton.Line size="lg" width="1/3" />
              <Skeleton.Line size="xs" width="3/4" />
              <Skeleton.Line size="xs" width="1/2" />
            </span>
          )}
        </For>
      </span>
      <span class="grid gap-3">
        <Skeleton.Line size="sm" width="1/4" />
        <Skeleton.Box class="h-36 w-full" />
      </span>
    </Skeleton.Root>
  );
}

/** One of the summary's headline numbers. */
export function UsageStat(props: {
  label: string;
  value: string;
  children?: JSX.Element;
}) {
  return (
    <div class="grid min-w-0 content-start gap-1 border-edge-muted py-3 @min-[561px]/usage:border-l @min-[561px]/usage:px-4 @min-[561px]/usage:first:border-l-0 @min-[561px]/usage:first:pl-0 @max-[560px]/usage:border-t @max-[560px]/usage:odd:pr-3 @max-[560px]/usage:even:border-l @max-[560px]/usage:even:pl-3">
      <dt class="text-xs text-ink-muted">{props.label}</dt>
      <dd class="grid gap-1">
        <span class="text-xl font-semibold tabular-nums leading-7 text-ink">
          {props.value}
        </span>
        <span class="text-xs leading-4 text-ink-muted">{props.children}</span>
      </dd>
    </div>
  );
}

/** A section of the summary: its heading, a note beside it, and its rows. */
export function UsageSection(props: {
  title: string;
  aside?: JSX.Element;
  /** Column heads, laid out like the rows. */
  head?: JSX.Element;
  children: JSX.Element;
  class?: string;
}) {
  return (
    <section class={cn('grid min-w-0 content-start', props.class)}>
      <header class="flex items-baseline justify-between gap-3 pb-2">
        <h3 class="text-sm font-normal text-ink-muted">{props.title}</h3>
        <Show when={props.aside}>
          <span class="text-xs text-ink-muted">{props.aside}</span>
        </Show>
      </header>
      {props.head}
      <ul class="grid border-t border-edge-muted">{props.children}</ul>
    </section>
  );
}

/** How much of the whole a row is, as a bar. */
function ShareMeter(props: { percent: number }) {
  return (
    <span
      aria-hidden="true"
      class="h-1 min-w-0 flex-1 overflow-hidden rounded-full bg-ink/10"
    >
      <span
        class="block h-full rounded-full bg-accent"
        style={{ width: `${Math.min(100, Math.max(0, props.percent))}%` }}
      />
    </span>
  );
}

function shareText(percent: number) {
  return `${new Intl.NumberFormat(formatLocale(), {
    maximumFractionDigits: 0,
  }).format(percent)}%`;
}

/** The step table's column heads; hidden where rows stack. */
export function StepUsageHead() {
  return (
    <div
      aria-hidden="true"
      class="grid grid-cols-[minmax(0,1fr)_3.5rem_5rem_4rem_9rem] gap-x-3 pb-2 text-xs text-ink-muted @max-[560px]/usage:hidden"
    >
      <span>{t('routineUsage.columnStep')}</span>
      <span class="text-right">{t('routineUsage.columnRuns')}</span>
      <span class="text-right">{t('routineUsage.columnAvgTokens')}</span>
      <span class="text-right">{t('routineUsage.columnUsage')}</span>
      <span>{t('routineUsage.columnShare')}</span>
    </div>
  );
}

/**
 * A step's usage: its runs, tokens per run, usage and share of the total.
 * A step no total counts has no share.
 */
export function StepUsageRow(props: {
  name: string;
  kind?: string;
  /** Unknown for a row over several steps. */
  runs?: number;
  avgTokens: string;
  usage: string;
  share?: number;
  /** Never billed, so greyed. */
  muted?: boolean;
}) {
  const runs = () =>
    props.runs === undefined
      ? undefined
      : new Intl.NumberFormat(formatLocale()).format(props.runs);
  return (
    <li
      class={cn(
        'grid grid-cols-[minmax(0,1fr)_3.5rem_5rem_4rem_9rem] items-center gap-x-3 border-b border-edge-muted py-3 last:border-b-0',
        '@max-[560px]/usage:grid-cols-[minmax(0,1fr)_auto]',
        props.muted && 'text-ink-muted'
      )}
    >
      <span class="grid min-w-0">
        <span
          class={cn(
            'truncate text-sm font-medium',
            props.muted ? 'text-ink-muted' : 'text-ink'
          )}
        >
          {props.name}
        </span>
        <span class="truncate text-xs text-ink-muted">
          {props.kind}
          {/* Where the columns don't fit, their numbers join this line. */}
          <Show when={runs()}>
            {(count) => (
              <span class="hidden @max-[560px]/usage:inline">
                {props.kind ? ' · ' : ''}
                {t('routineUsage.stepRunsAvg', {
                  runs: count(),
                  avg: props.avgTokens,
                })}
              </span>
            )}
          </Show>
        </span>
      </span>
      <span class="text-right text-sm tabular-nums @max-[560px]/usage:hidden">
        {runs() ?? '–'}
      </span>
      <span class="text-right text-sm tabular-nums @max-[560px]/usage:hidden">
        {props.avgTokens}
      </span>
      <span class="text-right text-sm font-medium tabular-nums">
        {props.usage}
      </span>
      <span class="flex items-center gap-2 @max-[560px]/usage:hidden">
        <Show
          when={
            props.share !== undefined ? { percent: props.share } : undefined
          }
        >
          {(share) => (
            <>
              <ShareMeter percent={share().percent} />
              <span class="w-8 text-right text-xs tabular-nums text-ink-muted">
                {shareText(share().percent)}
              </span>
            </>
          )}
        </Show>
      </span>
    </li>
  );
}

/** A row of a two-column usage list: a name and detail, then usage. */
export function UsageListRow(props: {
  name: string;
  detail?: string;
  usage: string;
  /** Its share of the whole, under the usage. */
  share?: number;
  muted?: boolean;
  /** Opens what the row is about. */
  onOpen?: () => void;
}) {
  const body = (
    <>
      <span class="grid min-w-0">
        <span
          class={cn(
            'truncate text-sm font-medium',
            props.muted ? 'text-ink-muted' : 'text-ink'
          )}
        >
          {props.name}
        </span>
        <Show when={props.detail}>
          <span class="truncate text-xs text-ink-muted">{props.detail}</span>
        </Show>
      </span>
      <span class="grid justify-items-end">
        <span
          class={cn(
            'text-sm tabular-nums',
            props.muted ? 'text-ink-muted' : 'font-medium text-ink'
          )}
        >
          {props.usage}
        </span>
        <Show when={props.share !== undefined}>
          <span class="text-xs tabular-nums text-ink-muted">
            {shareText(props.share ?? 0)}
          </span>
        </Show>
      </span>
    </>
  );
  return (
    <li class="border-b border-edge-muted last:border-b-0">
      <Show
        when={props.onOpen}
        fallback={
          <div class="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 py-3">
            {body}
          </div>
        }
      >
        {(open) => (
          <button
            type="button"
            data-press-surface
            class="-mx-2 grid w-[calc(100%+1rem)] grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 rounded-lg px-2 py-3 text-left outline-none focus-visible:bg-list-highlighted not-touch:hover:bg-list-hover"
            onClick={() => open()()}
          >
            {body}
          </button>
        )}
      </Show>
    </li>
  );
}

/** One of the heaviest runs, which opens it. */
export function HeavyRunRow(props: {
  outcome: RunOutcome;
  /** Absent while it loads: a line stands in for it. */
  title?: string;
  day?: string;
  usage: string;
  onOpen?: () => void;
}) {
  return (
    <li class="border-b border-edge-muted last:border-b-0">
      <button
        type="button"
        data-press-surface
        disabled={!props.onOpen}
        class="-mx-2 grid w-[calc(100%+1rem)] grid-cols-[1rem_minmax(0,1fr)_auto_auto_1rem] items-center gap-x-2.5 rounded-lg px-2 py-2.5 text-left outline-none focus-visible:bg-list-highlighted not-touch:enabled:hover:bg-list-hover touch:min-h-[44px]"
        onClick={() => props.onOpen?.()}
      >
        <OutcomeDot outcome={props.outcome} />
        <span class="min-w-0 truncate text-sm font-medium text-ink">
          <Show
            when={props.title !== undefined}
            fallback={<LoadingRunTitle size="sm" width={140} />}
          >
            {props.title}
          </Show>
        </span>
        <span class="whitespace-nowrap text-xs text-ink-muted @max-[560px]/usage:hidden">
          {props.day ?? ''}
        </span>
        <span class="text-right text-sm font-medium tabular-nums text-ink">
          {props.usage}
        </span>
        <CaretRightIcon class="size-3.5 text-ink-extra-muted" />
      </button>
    </li>
  );
}
