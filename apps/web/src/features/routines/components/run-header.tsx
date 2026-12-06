import { t } from '@app/lib/i18n';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import { cn } from '@ui';
import { children, For, type JSX, Show } from 'solid-js';
import type { HistoryRecord } from '../core/history';
import { failurePoint } from '../core/run-summary';
import { runOutcome } from '../core/step-history';
import { LoadingRunTitle, OutcomeDot } from './run-list-row';
import {
  formatDuration,
  outcomeText,
  runDateTime,
  runDuration,
} from './run-text';

/** A wait for a free slot worth showing. */
const SHOWN_WAIT_MS = 1000;

/** The longest any of a run's code steps queued for a free slot. */
function longestWait(record: HistoryRecord): number | undefined {
  const waits = (record.steps ?? []).flatMap((step) =>
    step.kind === 'code' && step.waitedMs !== undefined ? [step.waitedMs] : []
  );
  const longest = Math.max(0, ...waits);
  return longest >= SHOWN_WAIT_MS ? longest : undefined;
}

/**
 * A run's header: how it ended, when and for how long, what it was about,
 * and what started it, with the item it was about a click away.
 */
export function RunHeader(props: {
  record: HistoryRecord;
  /** Absent while it loads: a line stands in for it. */
  title?: string;
  /** What started the run, when, and since when; absent for older runs. */
  startLine?: string;
  /** Opens the item the run's event was about, when the app can. */
  onOpenItem?: () => void;
  /** At the end of the top line, such as what the run spent on AI. */
  aside?: JSX.Element;
}) {
  const aside = children(() => props.aside);
  const outcome = () => runOutcome(props.record);
  const outcomeLabel = () => {
    const failed = outcome() === 'failed' && failurePoint(props.record);
    return failed
      ? t('routineRuns.outcomeFailedAt', { step: failed.index + 1 })
      : outcomeText(outcome());
  };
  const meta = () => {
    // A skipped run never started, so it took no time worth showing.
    const took = props.record.skipped ? undefined : runDuration(props.record);
    return [
      runDateTime(props.record),
      took === undefined
        ? undefined
        : t('routineRuns.took', { duration: formatDuration(took) }),
    ].filter(Boolean);
  };
  const chips = () => {
    const wait = longestWait(props.record);
    const actsAs = props.record.run?.codeActsAs;
    const hasCode = props.record.steps?.some((step) => step.kind === 'code');
    return [
      wait === undefined
        ? undefined
        : t('routineRuns.waited', { duration: formatDuration(wait) }),
      actsAs && hasCode
        ? actsAs === 'owner'
          ? t('routineRuns.actsAsOwner')
          : t('routineRuns.actsAsAgent')
        : undefined,
    ].filter((chip): chip is string => Boolean(chip));
  };
  return (
    <header class="grid min-w-0 gap-1.5">
      <div class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-xs">
        <span
          class={cn(
            'inline-flex items-center gap-1 font-medium',
            outcome() === 'succeeded' && 'text-success',
            outcome() === 'failed' && 'text-failure',
            outcome() !== 'succeeded' &&
              outcome() !== 'failed' &&
              'text-ink-muted'
          )}
        >
          <OutcomeDot outcome={outcome()} class="-ml-1" hideLabel />
          {outcomeLabel()}
        </span>
        <span class="text-ink-muted">{meta().join(' · ')}</span>
        <For each={chips()}>
          {(chip) => (
            <span class="rounded-full border border-edge-muted px-2 py-0.5 text-ink-muted">
              {chip}
            </span>
          )}
        </For>
        <Show when={aside()}>
          <div class="ml-auto shrink-0">{aside()}</div>
        </Show>
      </div>
      <h2 class="min-w-0 break-words text-lg font-semibold leading-6 text-ink">
        <Show
          when={props.title !== undefined}
          fallback={<LoadingRunTitle size="lg" width={220} class="leading-6" />}
        >
          {props.title}
        </Show>
      </h2>
      <Show when={props.startLine}>
        {(line) => (
          <p class="flex min-w-0 flex-wrap items-center gap-x-2 text-sm text-ink-muted">
            <span class="min-w-0">{line()}</span>
            <Show when={props.onOpenItem}>
              {(open) => (
                <button
                  type="button"
                  class="inline-flex items-center gap-0.5 text-accent-ink underline-offset-2 not-touch:hover:underline"
                  onClick={() => open()()}
                >
                  {t('routineRuns.openItem')}
                  <ArrowUpRightIcon class="size-3.5" />
                </button>
              )}
            </Show>
          </p>
        )}
      </Show>
    </header>
  );
}
