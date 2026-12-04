import type { CalendarGridTaskDrops } from '@app/features/calendar/components/CalendarGrid';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import {
  createTaskDropQueue,
  droppedDueDates,
} from '@app/features/calendar/core/task-drop';
import type { CalendarTimeFormat } from '@app/features/calendar/types';
import {
  type CalendarTaskItem,
  calendarTaskOf,
  taskPropertyOf,
} from '@app/features/calendar/utils/calendar-task-entity';
import { usePlanSpan } from '@app/features/time-tracking/plan-time';
import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { untilAborted } from '@core/util/abort-signal';
import { isTaskEntity } from '@entity';
import {
  buildDueDateDefaultProperty,
  buildStartDateDefaultProperty,
} from '@entity/extractors-property';
import type { Span } from '@macro-inc/observability';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { hasTimeAt, startDueOf } from '@property/utils/start-due';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { fetchGraphqlSoupEntities } from '@queries/soup/graphql/fetch-page';
import { graphqlSoupEntity } from '@queries/soup/graphql/soup-entity';
import { ResultAsync } from 'neverthrow';
import { TaskDropQuestion } from './task-drop-question';

const runTaskDrop = createTaskDropQueue();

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
  const userId = useUserId();
  const planSpan = usePlanSpan('calendar.drag');
  const save = useBulkSaveEntityPropertiesMutation();
  const host = useCalendarComposerHost();
  const readTask = async (taskId: string, signal?: AbortSignal) => {
    const viewer = userId();
    const read = fetchGraphqlSoupEntities(
      [{ entityType: 'TASK', entityId: taskId }],
      { requestPolicy: 'cache-first', signal }
    );
    const result = await ResultAsync.fromPromise(
      signal ? untilAborted(read, signal) : read,
      (error) => error
    );
    if (signal?.aborted || userId() !== viewer) return;
    const record = result.isOk()
      ? result.value.items.find((item) => item.id === taskId)
      : undefined;
    const entity = record && graphqlSoupEntity(record);
    if (entity && isTaskEntity(entity)) return calendarTaskOf(entity);
    toast.failure(t('calendar.taskDropUnavailable'));
  };
  const taskOf = (taskId: string, signal: AbortSignal) => {
    const viewer = userId();
    return runTaskDrop(`${viewer}:${taskId}`, async () => {
      if (signal.aborted || userId() !== viewer) return;
      return readTask(taskId, signal);
    });
  };

  /**
   * Sets a task's due date as its date picker would, the start following, in
   * one interaction trace. The save shows at once; a failed one puts the
   * dates back and says so in the properties' own toast.
   */
  const saveDue = async (
    task: CalendarTaskItem,
    at: Date,
    allDay: boolean,
    span: Span
  ) => {
    const viewer = userId();
    const start = taskPropertyOf(task.entity, SYSTEM_PROPERTY_IDS.START_DATE);
    const due = taskPropertyOf(task.entity, SYSTEM_PROPERTY_IDS.DUE_DATE);
    const picked = droppedDueDates(startDueOf(start, due), at, allDay);
    span.setAttr('calendar.drop.changed', picked.changed.join(','));
    // As in the date picker, each dependent date waits for the previous save.
    // A bulk write orders optimism only and can race with the cache disabled.
    for (const field of picked.changed) {
      if (userId() !== viewer) {
        span.setAttr('calendar.drop.outcome', 'cancelled');
        return;
      }
      const saved = await ResultAsync.fromPromise(
        save.mutateAsync(
          {
            properties: [
              {
                entityId: task.id,
                entityType: 'TASK',
                property:
                  field === 'due'
                    ? (due ?? buildDueDateDefaultProperty())
                    : (start ?? buildStartDateDefaultProperty()),
                apiValues: {
                  valueType: 'DATE',
                  value: picked.dates[field],
                  ...(hasTimeAt(picked.dates, field) ? { hasTime: true } : {}),
                },
              },
            ],
          },
          { trace: span }
        ),
        (error) => error
      );
      if (saved.isErr()) {
        span.setAttr('calendar.drop.outcome', 'failed');
        span.error('Could not save dropped task dates');
        return;
      }
    }
    span.setAttr('calendar.drop.outcome', 'saved');
  };
  const setDue = async (task: CalendarTaskItem, at: Date, allDay: boolean) => {
    const viewer = userId();
    const interaction = beginInteraction('calendar.task.drop_due', {
      attributes: {
        'task.id': task.id,
        'calendar.drop.target': allDay ? 'day' : 'time',
      },
    });
    const queued = interaction.span.span('calendar.task.drop_due.queue');
    try {
      await runTaskDrop(`${viewer}:${task.id}`, async () => {
        queued.end();
        if (userId() !== viewer) {
          interaction.span.setAttr('calendar.drop.outcome', 'cancelled');
          return;
        }
        // Another calendar may have saved since the question opened. Read its
        // settled dates before deciding which fields this confirmation changes.
        const current = await interaction.span.span(
          'calendar.task.drop_due.read',
          () => readTask(task.id)
        );
        if (userId() !== viewer) {
          interaction.span.setAttr('calendar.drop.outcome', 'cancelled');
          return;
        }
        if (!current) {
          interaction.span.setAttr('calendar.drop.outcome', 'failed');
          interaction.span.error('Could not read dropped task dates');
          return;
        }
        await saveDue(current, at, allDay, interaction.span);
      });
    } finally {
      queued.end();
      interaction.end();
    }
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
