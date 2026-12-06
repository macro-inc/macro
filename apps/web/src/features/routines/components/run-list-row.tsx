import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { cn } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import type { RunOutcome } from '../core/step-history';
import { outcomeText } from './run-text';

/** How a run ended, as a dot: filled when it acted or failed, hollow when it didn't. */
export function OutcomeDot(props: {
  outcome: RunOutcome;
  class?: string;
  /** The outcome is in words beside the dot already. */
  hideLabel?: boolean;
}) {
  return (
    <span
      class={cn(
        'flex size-4 shrink-0 items-center justify-center',
        props.class
      )}
    >
      <span
        aria-hidden="true"
        class={cn(
          'size-1.5 rounded-full',
          props.outcome === 'succeeded' && 'bg-success',
          props.outcome === 'failed' && 'bg-failure',
          props.outcome === 'running' && 'bg-accent',
          props.outcome === 'stopped' && 'bg-ink-extra-muted',
          (props.outcome === 'skipped' || props.outcome === 'nothing') &&
            'border border-ink-extra-muted'
        )}
      />
      <Show when={!props.hideLabel}>
        <span class="sr-only">{outcomeText(props.outcome)}</span>
      </Show>
    </span>
  );
}

/** A line standing in for a run's title while it loads. */
export function LoadingRunTitle(props: {
  size: 'sm' | 'lg';
  width: number;
  /** Fits the line to its text, such as a heading's line height. */
  class?: string;
}) {
  return (
    <Skeleton.Root label={t('routineRuns.loadingRun')} class="inline-flex">
      <Skeleton.Line
        size={props.size}
        width={props.width}
        class={props.class}
      />
    </Skeleton.Root>
  );
}

/** One run in the list: how it ended, what it was about, when, and what it did. */
export function RunListRow(props: {
  /** Marks the row, so the list can tell which run has focus. */
  runId?: string;
  outcome: RunOutcome;
  /** Absent while it loads: a line stands in for it. */
  title?: string;
  summary?: string;
  /** The summary is a failure, shown in red. */
  failure?: boolean;
  time?: string;
  /** What the run spent on AI, under its time; absent when not shown. */
  usage?: string;
  selected?: boolean;
  /** Selected only until someone chooses, so narrow screens don't mark it. */
  selectedByDefault?: boolean;
  /** Chooses the run; Shift asks for a new split. Absent for a run still starting. */
  onSelect?: (newSplit: boolean) => void;
}) {
  const quiet = () =>
    props.outcome === 'skipped' || props.outcome === 'nothing';
  return (
    <div
      role="listitem"
      aria-label={props.title ?? t('routineRuns.loadingRun')}
      data-run-id={props.runId}
    >
      <button
        type="button"
        disabled={!props.onSelect}
        aria-current={props.selected ? 'true' : undefined}
        data-press-surface
        class={cn(
          'grid w-full grid-cols-[1rem_minmax(0,1fr)_auto] items-start gap-x-2.5 gap-y-0.5 rounded-[10px] px-2.5 py-2 text-left touch:min-h-[44px]',
          'outline-none focus-visible:bg-list-highlighted not-touch:enabled:hover:bg-list-hover',
          props.selected && 'bg-list-highlighted',
          props.selectedByDefault && '@max-[720px]/runs:bg-transparent'
        )}
        onClick={(event) => props.onSelect?.(event.shiftKey)}
        onKeyDown={(event) => {
          if (event.key !== 'Enter') return;
          event.preventDefault();
          props.onSelect?.(event.shiftKey);
        }}
      >
        <OutcomeDot outcome={props.outcome} class="mt-0.5" />
        <span
          class={cn(
            'min-w-0 truncate text-sm',
            quiet() ? 'text-ink-muted' : 'font-medium text-ink'
          )}
        >
          <Show
            when={props.title !== undefined}
            fallback={<LoadingRunTitle size="sm" width={140} />}
          >
            {props.title}
          </Show>
        </span>
        <time class="whitespace-nowrap pt-0.5 text-xs tabular-nums text-ink-muted">
          {props.time ?? ''}
        </time>
        <Show when={props.summary}>
          <span
            class={cn(
              'col-start-2 row-start-2 min-w-0 truncate text-xs',
              props.usage === undefined && 'col-span-2',
              props.failure ? 'text-failure' : 'text-ink-muted'
            )}
          >
            {props.summary}
          </span>
        </Show>
        <Show when={props.usage}>
          {(usage) => (
            <span class="col-start-3 row-start-2 whitespace-nowrap text-right text-xs tabular-nums text-ink-muted">
              {usage()}
            </span>
          )}
        </Show>
      </button>
    </div>
  );
}

/** The row consecutive skips after the first fold into. */
export function MoreSkippedRow(props: {
  /** Marks the row, so the list can find a fold's toggle. */
  foldKey?: string;
  count: number;
  time?: string;
  open: boolean;
  onToggle: () => void;
}) {
  const label = () => t('routineRuns.moreSkipped', { count: props.count });
  return (
    <div role="listitem" aria-label={label()} data-fold-key={props.foldKey}>
      <button
        type="button"
        aria-expanded={props.open}
        data-press-surface
        class={cn(
          'grid w-full grid-cols-[1rem_minmax(0,1fr)_auto] items-center gap-x-2.5 rounded-[10px] px-2.5 py-2 text-left touch:min-h-[44px]',
          'outline-none focus-visible:bg-list-highlighted not-touch:hover:bg-list-hover'
        )}
        onClick={() => props.onToggle()}
      >
        <OutcomeDot outcome="skipped" />
        <span class="flex min-w-0 items-center gap-1 text-sm text-ink-muted">
          <span class="truncate">{label()}</span>
          <CaretDownIcon
            class={cn(
              'size-3 shrink-0 transition-transform duration-120 motion-reduce:transition-none',
              props.open && 'rotate-180'
            )}
          />
        </span>
        <time class="whitespace-nowrap text-xs tabular-nums text-ink-muted">
          {props.time ?? ''}
        </time>
      </button>
    </div>
  );
}
