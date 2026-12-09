import { TimerCount } from '@app/features/time-tracking/components/timer-count';
import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Show } from 'solid-js';
import {
  type CalendarSessionBlock,
  sessionStatusTone,
} from '../../core/calendar-session';
import type { CalendarTimeFormat } from '../../types';
import {
  formatCompactCalendarTime,
  formatCompactCalendarTimeRange,
} from '../../utils/time-format';
import { TaskCheck } from '../tasks/TaskCheck';

/**
 * A block of a task's time on an Agenda day, where an event of its span
 * would show: its start, then its checkbox, title and span on the block's
 * own surface. The block opens its details.
 */
export function AgendaSessionRow(props: {
  block: CalendarSessionBlock;
  timeFormat: CalendarTimeFormat;
  canComplete: boolean;
  onComplete: () => void;
  timerSeconds?: number;
  onSelect: (element: HTMLElement) => void;
}) {
  const title = () =>
    props.block.task?.title || t('calendar.agendaUntitledTask');
  return (
    <div
      class="flex w-full max-w-2xl items-start gap-3 px-5 py-1"
      data-calendar-session={props.block.blockId}
      data-session-kind={props.block.kind}
    >
      <time
        class="w-16 shrink-0 pt-2 text-xs text-ink-muted tabular-nums"
        dateTime={props.block.start.toISOString()}
      >
        {formatCompactCalendarTime(props.block.start, props.timeFormat)}
      </time>
      <div
        class="calendar-agenda-session flex min-w-0 flex-1 items-center gap-2 overflow-hidden rounded-md px-2"
        data-session-kind={props.block.kind}
        data-status-tone={sessionStatusTone(props.block.task)}
        data-completed={props.block.task?.completed || undefined}
        data-timing={props.timerSeconds !== undefined || undefined}
      >
        <Show when={props.block.task}>
          {(task) => (
            <TaskCheck
              title={title()}
              statusId={task().statusId}
              completed={task().completed}
              canComplete={props.canComplete}
              onComplete={props.onComplete}
              class="size-4"
            />
          )}
        </Show>
        <Button
          variant="ghost"
          appearance="bare"
          size="lg"
          class="min-w-0 flex-1 text-inherit"
          onClick={(event) => props.onSelect(event.currentTarget)}
        >
          <span class="flex min-w-0 flex-1 flex-col items-start py-1 text-left">
            <span class="calendar-event-title w-full truncate text-sm font-semibold">
              {title()}
            </span>
            <span class="text-xs font-normal opacity-85 tabular-nums">
              {formatCompactCalendarTimeRange(
                props.block.start,
                props.block.end,
                props.timeFormat
              )}
            </span>
          </span>
        </Button>
        <Show when={props.timerSeconds}>
          {(seconds) => (
            <TimerCount
              compact
              seconds={seconds()}
              class="text-xs text-failure"
            />
          )}
        </Show>
      </div>
    </div>
  );
}
