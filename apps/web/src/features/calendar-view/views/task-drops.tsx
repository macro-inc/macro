import type { CalendarGridTaskDrops } from '@app/features/calendar/components/CalendarGrid';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import { droppedDueDates } from '@app/features/calendar/core/task-drop';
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
import { isTaskEntity } from '@entity';
import {
  buildDueDateDefaultProperty,
  buildStartDateDefaultProperty,
} from '@entity/extractors-property';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { hasTimeAt, startDueOf } from '@property/utils/start-due';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { fetchGraphqlSoupEntities } from '@queries/soup/graphql/fetch-page';
import { graphqlSoupEntity } from '@queries/soup/graphql/soup-entity';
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
  const userId = useUserId();
  const planSpan = usePlanSpan('calendar.drag');
  const save = useBulkSaveEntityPropertiesMutation();
  const host = useCalendarComposerHost();
  const taskOf = async (taskId: string, signal: AbortSignal) => {
    const viewer = userId();
    const result = await ResultAsync.fromPromise(
      fetchGraphqlSoupEntities([{ entityType: 'TASK', entityId: taskId }], {
        requestPolicy: 'cache-first',
        signal,
      }),
      (error) => error
    );
    if (signal.aborted || userId() !== viewer) return;
    const record = result.isOk()
      ? result.value.items.find((item) => item.id === taskId)
      : undefined;
    const entity = record && graphqlSoupEntity(record);
    if (entity && isTaskEntity(entity)) return calendarTaskOf(entity);
    toast.failure(t('calendar.taskDropUnavailable'));
  };

  /**
   * Sets a task's due date as its date picker would, the start following, in
   * one interaction trace. The save shows at once; a failed one puts the
   * dates back and says so in the properties' own toast.
   */
  const setDue = async (task: CalendarTaskItem, at: Date, allDay: boolean) => {
    const start = taskPropertyOf(task.entity, SYSTEM_PROPERTY_IDS.START_DATE);
    const due = taskPropertyOf(task.entity, SYSTEM_PROPERTY_IDS.DUE_DATE);
    const picked = droppedDueDates(startDueOf(start, due), at, allDay);
    const interaction = beginInteraction('calendar.task.drop_due', {
      attributes: {
        'task.id': task.id,
        'calendar.drop.target': allDay ? 'day' : 'time',
        'calendar.drop.changed': picked.changed.join(','),
      },
    });
    try {
      // As in the date picker, each dependent date waits for the previous save.
      // A bulk write orders optimism only and can race with the cache disabled.
      for (const field of picked.changed) {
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
                    ...(hasTimeAt(picked.dates, field)
                      ? { hasTime: true }
                      : {}),
                  },
                },
              ],
            },
            { trace: interaction.span }
          ),
          (error) => error
        );
        if (saved.isErr()) {
          interaction.span.setAttr('calendar.drop.outcome', 'failed');
          interaction.span.error('Could not save dropped task dates');
          return;
        }
      }
      interaction.span.setAttr('calendar.drop.outcome', 'saved');
    } finally {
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
