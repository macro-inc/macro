import { deepEqual } from '@core/util/compareUtils';
import { type Accessor, createMemo, indexArray } from 'solid-js';
import {
  type CalendarTask,
  type CalendarTaskRange,
  taskDueWindows,
  tasksDueIn,
} from '../core/calendar-task';

/** Extra task ids requested per Soup due-window query, matching the sidebar. */
export const DUE_EXTRA_CHUNK_SIZE = 20;

export interface DueWindowSource<T extends CalendarTask = CalendarTask> {
  active: Accessor<boolean>;
  tasks: Accessor<readonly T[] | undefined>;
  failed: Accessor<boolean>;
}

const sameWindow = (
  left: CalendarTaskRange | undefined,
  right: CalendarTaskRange | undefined
) =>
  left?.start.getTime() === right?.start.getTime() &&
  left?.end.getTime() === right?.end.getTime();

function chunkTaskIds(ids: readonly string[]): string[][] {
  const unique = [...new Set(ids)];
  const chunks: string[][] = [];
  for (let index = 0; index < unique.length; index += DUE_EXTRA_CHUNK_SIZE) {
    chunks.push(unique.slice(index, index + DUE_EXTRA_CHUNK_SIZE));
  }
  return chunks;
}

/**
 * The tasks due on a page's days, from the due windows covering it, once every
 * required window has them all. Optional extra sources (such as hand-added or
 * planned tasks read by id) merge in without duplicates as they answer, and
 * never delay or blank the required windows while loading or if they fail.
 * A window reads again on every Soup cache change, each backfill page included,
 * and maps every task anew; a list equal to the one the page holds keeps it,
 * so the grid does not redraw every flag and event.
 */
export function createTasksDueInRange<T extends CalendarTask>(
  range: Accessor<CalendarTaskRange | undefined>,
  windows: Accessor<readonly Accessor<readonly T[] | undefined>[]>,
  extras?: Accessor<readonly Accessor<readonly T[] | undefined>[]>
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

      for (const tasks of extras?.() ?? []) {
        const loaded = tasks();
        if (!loaded) continue;
        for (const task of loaded) {
          if (!byId.has(task.id)) byId.set(task.id, task);
        }
      }

      return tasksDueIn([...byId.values()], current);
    },
    [],
    { equals: deepEqual }
  );
}

/**
 * Tasks due on a calendar page's days: the viewer's own tasks from the shared
 * 91-day windows covering the page, merged with chunked by-id window reads for
 * extra tasks in the calendar's Tasks list. Pending and failed status reflect
 * only the primary windows so extra reads never delay or blank my own flags.
 */
export function createCalendarTaskDues<T extends CalendarTask>(options: {
  range: Accessor<CalendarTaskRange | undefined>;
  enabled?: Accessor<boolean>;
  extraIds?: Accessor<readonly string[]>;
  readWindow: (
    window: Accessor<CalendarTaskRange | undefined>,
    ids?: Accessor<readonly string[]>
  ) => DueWindowSource<T>;
}) {
  const enabled = options.enabled ?? (() => true);
  const extraIds = options.extraIds ?? (() => []);

  const windows = createMemo(() => {
    const current = options.range();
    return enabled() && current ? taskDueWindows(current) : [];
  });
  const first = createMemo(() => windows()[0], undefined, {
    equals: sameWindow,
  });
  const second = createMemo(() => windows()[1], undefined, {
    equals: sameWindow,
  });

  const reads = [first, second].map((window) => options.readWindow(window));

  const firstChunks = createMemo(
    () => (first() ? chunkTaskIds(extraIds()) : []),
    [],
    { equals: deepEqual }
  );
  const secondChunks = createMemo(
    () => (second() ? chunkTaskIds(extraIds()) : []),
    [],
    { equals: deepEqual }
  );
  const firstExtras = indexArray(firstChunks, (chunk) =>
    options.readWindow(first, chunk)
  );
  const secondExtras = indexArray(secondChunks, (chunk) =>
    options.readWindow(second, chunk)
  );

  const active = () => reads.filter((read) => read.active());
  const failed = () => active().some((read) => read.failed());
  const pending = () =>
    !failed() && active().some((read) => read.tasks() === undefined);

  const tasks = createTasksDueInRange(
    options.range,
    () => active().map((read) => read.tasks),
    () => [...firstExtras(), ...secondExtras()].map((read) => read.tasks)
  );

  return { tasks, pending, failed };
}
