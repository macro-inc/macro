import type { CalendarGridTaskDrops } from '@app/features/calendar/components/CalendarGrid';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import { droppedDueDates } from '@app/features/calendar/core/task-drop';
import { useCalendarOpenTasks } from '@app/features/calendar/hooks/use-calendar-tasks';
import type { CalendarTimeFormat } from '@app/features/calendar/types';
import { taskPropertyOf } from '@app/features/calendar/utils/calendar-task-entity';
import { usePlanSpan } from '@app/features/time-tracking/plan-time';
import { beginInteraction } from '@app/observability/flow';
import {
  buildDueDateDefaultProperty,
  buildStartDateDefaultProperty,
} from '@entity/extractors-property';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { hasTimeAt, startDueOf } from '@property/utils/start-due';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { ResultAsync } from 'neverthrow';
import { TaskDropQuestion } from './task-drop-question';

/**
 * Tasks dragged from the Tasks list onto the calendar page in view: the
 * question a drop asks, over my open tasks, the plan the slot popover makes
 * and the due date the task's date picker sets.
 */
export function CalendarTaskDrops(props: {
  timeFormat: CalendarTimeFormat;
  returnFocus: () => HTMLElement | undefined;
  onHandle: (handle: CalendarGridTaskDrops | undefined) => void;
}) {
  const source = useCalendarOpenTasks();
  const planSpan = usePlanSpan('calendar.drag');
  const save = useBulkSaveEntityPropertiesMutation();
  const host = useCalendarComposerHost();
  const taskOf = (taskId: string) =>
    source.tasks().find((task) => task.id === taskId);

  /**
   * Sets a task's due date as its date picker would, the start following, in
   * one interaction trace. The save shows at once; a failed one puts the
   * dates back and says so in the properties' own toast.
   */
  const setDue = async (taskId: string, at: Date, allDay: boolean) => {
    const task = taskOf(taskId);
    if (!task) return;
    const start = taskPropertyOf(task.entity, SYSTEM_PROPERTY_IDS.START_DATE);
    const due = taskPropertyOf(task.entity, SYSTEM_PROPERTY_IDS.DUE_DATE);
    const picked = droppedDueDates(startDueOf(start, due), at, allDay);
    const interaction = beginInteraction('calendar.task.drop_due', {
      attributes: {
        'task.id': taskId,
        'calendar.drop.target': allDay ? 'day' : 'time',
        'calendar.drop.changed': picked.changed.join(','),
      },
    });
    const saved = await ResultAsync.fromPromise(
      save.mutateAsync({
        properties: picked.changed.map((field) => ({
          entityId: taskId,
          entityType: 'TASK' as const,
          property:
            field === 'due'
              ? (due ?? buildDueDateDefaultProperty())
              : (start ?? buildStartDateDefaultProperty()),
          apiValues: {
            valueType: 'DATE' as const,
            value: picked.dates[field],
            ...(hasTimeAt(picked.dates, field) ? { hasTime: true } : {}),
          },
        })),
      }),
      (error) => error
    );
    interaction.span.setAttr(
      'calendar.drop.outcome',
      saved.isOk() ? 'saved' : 'failed'
    );
    interaction.end();
  };

  return (
    <TaskDropQuestion
      capabilities={{
        task: taskOf,
        plan: planSpan.plan,
        refusal: planSpan.refusal,
        setDue,
      }}
      timeFormat={props.timeFormat}
      boundary={host?.boundary}
      returnFocus={props.returnFocus}
      onHandle={props.onHandle}
    />
  );
}
