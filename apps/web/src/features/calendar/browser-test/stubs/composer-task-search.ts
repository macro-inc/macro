import type { TaskEntityWithProperties } from '@entity';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { composerTaskResults } from '../../core/composer-task-results';
import type { CalendarTaskItem } from '../../utils/calendar-task-entity';

export type ComposerTask = CalendarTaskItem & { closed: boolean };

function task(
  id: string,
  title: string,
  due?: Date,
  closed = false
): ComposerTask {
  return {
    id,
    title,
    due,
    timed: false,
    completed: closed,
    canceled: false,
    closed,
    entity: { id } as TaskEntityWithProperties,
  };
}

// The viewer's open tasks, soonest due first, and the other tasks the app's
// task search finds once something is typed.
const MINE = [
  task('brief', 'Write the brief', new Date(2030, 0, 4)),
  task('review', 'Review the launch plan', new Date(2030, 0, 7)),
  task('notes', 'Tidy meeting notes'),
];
const FOUND = [
  task('budget', 'Draft the budget brief'),
  task('done', 'Old brief', undefined, true),
];

// `?tasks=failed` fails the first read; a retry reads the tasks above.
const FAILS =
  new URLSearchParams(window.location.search).get('tasks') === 'failed';

/** The composer's Task tab search, over the tasks above. */
export function useComposerTaskSearch(query: Accessor<string>) {
  const [failed, setFailed] = createSignal(FAILS);
  const results = createMemo(() =>
    failed() ? [] : composerTaskResults(MINE, FOUND, query())
  );
  return {
    results,
    loading: () => false,
    failed,
    retry: () => {
      setFailed(false);
      return Promise.resolve();
    },
  };
}
