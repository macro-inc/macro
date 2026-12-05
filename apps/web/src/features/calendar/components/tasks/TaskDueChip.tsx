import { t } from '@app/lib/i18n';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import FlagIcon from '@icon/system/regular/flag.svg';
import { cn } from '@ui/utils/classname';
import type { CalendarTask } from '../../core/calendar-task';
import { TaskCheck } from './TaskCheck';

/** The due date's flag, red once the task is overdue. */
export function TaskDueFlag(props: {
  overdue: boolean;
  label?: string;
  class?: string;
}) {
  return (
    <span
      role="img"
      aria-label={
        props.label ??
        (props.overdue ? t('calendar.taskOverdue') : t('calendar.taskDue'))
      }
      class={cn(
        'flex shrink-0',
        props.overdue ? 'text-failure' : 'text-ink-muted',
        props.class
      )}
    >
      <FlagIcon class="size-full" />
    </span>
  );
}

/**
 * A task's flag where a drop would set its due date, before it is set: its
 * status, title and flag, faded by the chip around it.
 */
export function TaskDuePreviewChip(props: { title: string }) {
  return (
    <span class="flex h-full min-w-0 items-center gap-1 px-1">
      <TaskStatusIcon completed={false} decorative class="size-3.5 shrink-0" />
      <span class="calendar-event-title min-w-0 flex-1 truncate">
        {props.title || t('calendar.untitledTask')}
      </span>
      <TaskDueFlag overdue={false} class="size-3" />
    </span>
  );
}

/**
 * A task's flag on its due day: its checkbox, its title and the due date's
 * flag. The chip around it opens the task.
 */
export function TaskDueChip(props: {
  task: CalendarTask;
  overdue: boolean;
  canComplete: boolean;
  onComplete: () => void;
}) {
  const title = () => props.task.title || t('calendar.untitledTask');
  return (
    <span
      class="flex h-full min-w-0 items-center gap-1 px-1"
      data-calendar-task-due={props.task.id}
      data-completed={props.task.completed || undefined}
      data-overdue={props.overdue || undefined}
    >
      <TaskCheck
        title={title()}
        statusId={props.task.statusId}
        completed={props.task.completed}
        canComplete={props.canComplete}
        onComplete={props.onComplete}
        class="size-3.5"
      />
      <span class="calendar-event-title min-w-0 flex-1 truncate">
        {title()}
      </span>
      <TaskDueFlag overdue={props.overdue} class="size-3" />
    </span>
  );
}
