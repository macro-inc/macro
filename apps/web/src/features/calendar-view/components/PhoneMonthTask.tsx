import { TaskCheck } from '@app/features/calendar/components/tasks/TaskCheck';
import { TaskDueFlag } from '@app/features/calendar/components/tasks/TaskDueChip';
import type { CalendarTaskRowActions } from '@app/features/calendar/hooks/use-calendar-task-flags';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import { t } from '@app/lib/i18n';

/**
 * A task due on the day, in the phone Month day sheet: its checkbox where an
 * event's calendar dot sits, then its title and flag, which open it.
 */
export function PhoneMonthTask(props: {
  task: CalendarTaskItem;
  actions: CalendarTaskRowActions;
  onOpen: (task: CalendarTaskItem) => void;
}) {
  const title = () => props.task.title || t('calendar.agendaUntitledTask');
  return (
    <div
      data-calendar-task={props.task.id}
      class="flex min-h-11 w-full items-center gap-2 rounded-xl px-2.5 text-sm text-ink"
    >
      <TaskCheck
        title={title()}
        statusId={props.task.statusId}
        completed={props.task.completed}
        canComplete={props.actions.canComplete(props.task)}
        onComplete={() => props.actions.complete(props.task)}
        class="size-4"
      />
      <button
        type="button"
        class="flex min-w-0 flex-1 items-center gap-2 self-stretch text-left"
        onClick={() => props.onOpen(props.task)}
      >
        <span class="min-w-0 flex-1 truncate font-medium">{title()}</span>
        <TaskDueFlag
          overdue={props.actions.isOverdue(props.task)}
          class="size-3.5"
        />
      </button>
    </div>
  );
}
