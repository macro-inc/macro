import { TimerCount } from '@app/features/time-tracking/components/timer-count';
import { formatClock } from '@app/features/time-tracking/core/timer-clock';
import { t } from '@app/lib/i18n';
import PlayIcon from '@icon/system/fill/play-fill.svg';
import StopIcon from '@icon/system/fill/stop-fill.svg';
import { Button } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import type { CalendarSessionBlock } from '../../core/calendar-session';

/**
 * A block's details: its task, which opens, and its time. A planned block
 * also starts the task's timer (or stops it while it runs) and is removed
 * here; a missed one is logged as planned in one press.
 */
export function SessionDetails(props: {
  block: CalendarSessionBlock;
  when: string;
  /** The running timer's count while it times this block's task. */
  timerSeconds: number | undefined;
  timerDisabled: boolean;
  startDisabled: boolean;
  /** The missed block's Log action, named for its length. */
  logLabel: string | undefined;
  onOpenTask: () => void;
  onStartTimer: () => void;
  onStopTimer: () => void;
  onLog: () => void;
  onRemove: () => void;
}) {
  const title = () => props.block.task?.title || t('calendar.untitledTask');
  return (
    <div class="flex min-w-0 flex-col gap-3">
      <div class="flex min-w-0 flex-col items-start gap-1">
        <Button
          variant="ghost"
          appearance="bare"
          class="-ms-2 max-w-[calc(100%+0.5rem)] justify-start text-left text-ink"
          disabled={!props.block.task}
          onClick={() => props.onOpenTask()}
        >
          <span class="min-w-0 text-sm font-semibold wrap-anywhere">
            {title()}
          </span>
        </Button>
        <span class="text-xs text-ink-muted tabular-nums">{props.when}</span>
      </div>
      <Show when={props.block.kind !== 'logged'}>
        <div class="flex flex-wrap items-center gap-1.5">
          <Switch>
            <Match when={props.timerSeconds !== undefined}>
              <Button
                variant="secondary"
                size="sm"
                disabled={props.timerDisabled}
                aria-label={t('timeTracking.stopTimerCount', {
                  count: formatClock(props.timerSeconds ?? 0),
                })}
                onClick={() => props.onStopTimer()}
              >
                <StopIcon class="size-3 shrink-0" />
                <TimerCount compact seconds={props.timerSeconds ?? 0} />
              </Button>
            </Match>
            <Match when={props.timerSeconds === undefined}>
              <Button
                variant="secondary"
                size="sm"
                disabled={props.startDisabled}
                onClick={() => props.onStartTimer()}
              >
                <PlayIcon class="size-3 shrink-0" />
                {t('timeTracking.startTimer')}
              </Button>
            </Match>
          </Switch>
          <Show when={props.logLabel}>
            {(label) => (
              <Button
                variant="secondary"
                size="sm"
                onClick={() => props.onLog()}
              >
                {label()}
              </Button>
            )}
          </Show>
          <Button
            variant="ghost"
            size="sm"
            class="ms-auto"
            onClick={() => props.onRemove()}
          >
            {t('calendar.removeSession')}
          </Button>
        </div>
      </Show>
    </div>
  );
}
