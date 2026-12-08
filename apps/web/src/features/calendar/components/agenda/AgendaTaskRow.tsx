import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import type { CalendarTask } from '../../core/calendar-task';
import type { CalendarTimeFormat } from '../../types';
import { formatCompactCalendarTime } from '../../utils/time-format';
import { TaskCheck } from '../tasks/TaskCheck';
import { TaskDueFlag } from '../tasks/TaskDueChip';

/**
 * A task due on an Agenda day, where an all-day event would show: the
 * due time (or All day), then the task's checkbox, title and flag.
 */
export function AgendaTaskRow(props: {
  task: CalendarTask;
  timeFormat?: CalendarTimeFormat;
  overdue: boolean;
  canComplete: boolean;
  onComplete: () => void;
  onOpen: () => void;
}) {
  const title = () => props.task.title || t('calendar.agendaUntitledTask');
  const timeLabel = () =>
    props.task.timed && props.task.due && props.timeFormat
      ? formatCompactCalendarTime(props.task.due, props.timeFormat)
      : t('calendar.allDay');
  return (
    <div
      class="flex w-full max-w-2xl items-start gap-3 px-5 py-1"
      data-calendar-task={props.task.id}
    >
      <span class="w-16 shrink-0 pt-2 text-xs text-ink-muted tabular-nums">
        {timeLabel()}
      </span>
      <div class="calendar-task-due-chip flex min-w-0 flex-1 items-center gap-2 overflow-hidden rounded-md border border-(--fc-event-border-color) bg-(--fc-event-bg-color) px-2 text-(--fc-event-text-color)">
        <TaskCheck
          title={title()}
          statusId={props.task.statusId}
          completed={props.task.completed}
          canComplete={props.canComplete}
          onComplete={props.onComplete}
          class="size-4"
        />
        <Button
          variant="ghost"
          appearance="bare"
          size="lg"
          class="min-w-0 flex-1 text-inherit"
          onClick={() => props.onOpen()}
        >
          <span class="flex min-w-0 flex-1 items-center gap-2 text-left">
            <span class="min-w-0 flex-1 truncate text-sm font-semibold">
              {title()}
            </span>
            <TaskDueFlag overdue={props.overdue} class="size-3.5" />
          </span>
        </Button>
      </div>
    </div>
  );
}
