import { useQuickAccessEntities } from '@property/editors/selectors/entityUtils';
import { type Accessor, createMemo } from 'solid-js';
import { composerTaskResults } from '../core/composer-task-results';
import {
  type CalendarTaskItem,
  calendarTaskOf,
} from '../utils/calendar-task-entity';
import { useCalendarOpenTasks } from './use-calendar-tasks';

export type ComposerTask = CalendarTaskItem & { closed: boolean };

const composerTask = (task: CalendarTaskItem): ComposerTask => ({
  ...task,
  closed: task.completed || task.canceled,
});

/**
 * The tasks the composer's Task tab offers: my open tasks, soonest due
 * first, and once something is typed, the other open tasks the app's task
 * search finds.
 */
export function useComposerTaskSearch(query: Accessor<string>) {
  const mine = useCalendarOpenTasks();
  const typed = () => query().trim().length > 0;
  const search = useQuickAccessEntities(
    () => 'TASK' as const,
    query,
    typed,
    undefined,
    typed
  );
  const found = createMemo(() =>
    search.items().map((item) => composerTask(calendarTaskOf(item.data)))
  );
  const results = createMemo(() =>
    composerTaskResults(mine.tasks().map(composerTask), found(), query())
  );
  const mineFailed = () => !!mine.error();
  const searchFailed = () => typed() && !!search.error();
  return {
    results,
    loading: () => mine.loading() || search.isSearching(),
    /** A read failed, and nothing it was to list is on screen. */
    failed: () => results().length === 0 && (mineFailed() || searchFailed()),
    retry: async () => {
      await Promise.all([
        mineFailed() ? mine.refetch() : undefined,
        searchFailed() ? search.retry() : undefined,
      ]);
    },
  };
}
