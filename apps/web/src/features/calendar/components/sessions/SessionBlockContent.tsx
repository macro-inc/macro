import { TimerCount } from '@app/features/time-tracking/components/timer-count';
import { t } from '@app/lib/i18n';
import { Show } from 'solid-js';
import type { CalendarSessionBlock } from '../../core/calendar-session';
import { TaskCheck } from '../tasks/TaskCheck';

/**
 * A block of a task's time on the grid: its checkbox and title on one line,
 * cut short like an event's, and the running timer's count while it times
 * this block. The block around it opens its details.
 */
export function SessionBlockContent(props: {
  block: CalendarSessionBlock;
  canComplete: boolean;
  onComplete: () => void;
  timerSeconds?: number;
}) {
  const title = () => props.block.task?.title || t('calendar.untitledTask');
  return (
    <span
      class="flex h-full min-w-0 items-start gap-1 overflow-hidden px-1 py-px"
      data-calendar-session={props.block.blockId}
      data-session-kind={props.block.kind}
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
            class="mt-px size-3.5"
          />
        )}
      </Show>
      <span class="calendar-event-title min-w-0 flex-1 truncate font-medium leading-tight">
        {title()}
      </span>
      <Show when={props.timerSeconds}>
        {(seconds) => (
          <TimerCount
            compact
            seconds={seconds()}
            class="text-xs leading-tight text-failure"
          />
        )}
      </Show>
    </span>
  );
}

/** A task dragged from the Tasks list, as the planned hour it would become. */
export function SessionDragPreview(props: { title: string }) {
  return (
    <span class="flex h-full min-w-0 items-start gap-1 overflow-hidden px-1 py-px">
      <span class="calendar-event-title min-w-0 flex-1 truncate font-medium leading-tight">
        {props.title || t('calendar.untitledTask')}
      </span>
    </span>
  );
}
