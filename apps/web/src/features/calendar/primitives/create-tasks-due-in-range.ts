import { deepEqual } from '@core/util/compareUtils';
import { type Accessor, createMemo } from 'solid-js';
import {
  type CalendarTask,
  type CalendarTaskRange,
  tasksDueIn,
} from '../core/calendar-task';

/**
 * The tasks due on a page's days, from the due windows covering it, once every
 * window has them all. A window reads again on every Soup cache change, each
 * backfill page included, and maps every task anew; a list equal to the one
 * the page holds keeps it, so the grid does not redraw every flag and event.
 */
export function createTasksDueInRange<T extends CalendarTask>(
  range: Accessor<CalendarTaskRange | undefined>,
  windows: Accessor<readonly Accessor<readonly T[] | undefined>[]>
): Accessor<T[]> {
  return createMemo<T[]>(
    () => {
      const current = range();
      const reading = windows();
      if (!current || reading.length === 0) return [];
      const byId = new Map<string, T>();
      for (const tasks of reading) {
        const loaded = tasks();
        if (!loaded) return [];
        for (const task of loaded) byId.set(task.id, task);
      }
      return tasksDueIn([...byId.values()], current);
    },
    [],
    { equals: deepEqual }
  );
}
