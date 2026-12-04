import { openEntityInSplitFromUnifiedList } from '@app/features/next-soup/utils';
import { beginInteraction } from '@app/observability/flow';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import { useBulkSaveEntityPropertiesMutation } from '@queries/properties/entity';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import { ResultAsync } from 'neverthrow';
import {
  type CalendarTaskItem,
  taskPropertyOf,
} from '../utils/calendar-task-entity';

export type CalendarTaskSurface = 'sidebar' | 'grid' | 'month' | 'agenda';

export interface CalendarTaskActions {
  /**
   * Opens the task beside the calendar, as Email guests do from event
   * details: in a new split, or the pane that already shows it.
   */
  open: (task: CalendarTaskItem, surface: CalendarTaskSurface) => void;
  /** Whether the checkbox can complete it: open, with a status to set. */
  canComplete: (task: CalendarTaskItem) => boolean;
  /**
   * Completes the task as swiping a row in the Tasks list does; the write
   * shows at once and a refused one says so, then calls `onRefused`.
   */
  complete: (
    task: CalendarTaskItem,
    surface: CalendarTaskSurface,
    onRefused?: () => void
  ) => void;
}

async function reportRefusal(saved: Promise<void>, onRefused?: () => void) {
  const result = await ResultAsync.fromPromise(saved, (error) => error);
  if (result.isErr()) onRefused?.();
}

export function useCalendarTaskActions(): CalendarTaskActions {
  const panel = useSplitPanel();
  const saveProperties = useBulkSaveEntityPropertiesMutation();
  const statusProperty = (task: CalendarTaskItem) =>
    taskPropertyOf(task.entity, SYSTEM_PROPERTY_IDS.STATUS);

  return {
    open: (task, surface) => {
      const interaction = beginInteraction('calendar.task.open', {
        attributes: { 'calendar.tasks.surface': surface },
      });
      fireAndForget(
        (async () => {
          try {
            await openEntityInSplitFromUnifiedList(task.entity, {
              splitHandle: panel?.handle,
              openInNewSplit: true,
            });
          } finally {
            interaction.end();
          }
        })(),
        'calendar.task.open'
      );
    },
    canComplete: (task) =>
      !task.completed && statusProperty(task) !== undefined,
    complete: (task, surface, onRefused) => {
      const property = statusProperty(task);
      if (task.completed || !property) return;
      const interaction = beginInteraction('calendar.task.complete', {
        attributes: { 'calendar.tasks.surface': surface },
      });
      const saved = saveProperties.mutateAsync({
        properties: [
          {
            entityId: task.id,
            entityType: EntityType.TASK,
            property,
            apiValues: {
              valueType: 'SELECT_STRING',
              values: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
            },
          },
        ],
      });
      interaction.end();
      fireAndForget(reportRefusal(saved, onRefused), 'calendar.task.complete');
    },
  };
}
