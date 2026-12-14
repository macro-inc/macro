import { createSearchState } from '@app/features/soup/search/create-search-state';
import { usePending } from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import { isTaskEntity } from '@entity';
import { isTaskClosed } from '@entity/utils/task-properties';
import { useQuickAccessEntities } from '@property/editors/selectors/entityUtils';
import { type Accessor, createMemo } from 'solid-js';
import { sidebarTaskResults } from '../core/sidebar-task-results';
import { sidebarTaskSearchRequest } from '../queries/sidebar-task-search';
import { calendarTaskOf } from '../utils/calendar-task-entity';
import { useCalendarTasksFlag } from './use-calendar-ui-flag';

/**
 * Recent open tasks, filtered at once as text is typed, then the open tasks
 * the indexed name search finds below them.
 */
export function useSidebarTaskSearch(text: Accessor<string>) {
  const userId = useUserId();
  const enabled = useCalendarTasksFlag();
  const typed = () => text().trim().length > 0;
  const recents = useQuickAccessEntities(
    () => 'TASK',
    () => '',
    () => enabled() && !!userId()
  );
  const suggested = createMemo(() =>
    recents
      .items()
      .filter((item) => !isTaskClosed(item.data))
      .map((item) => calendarTaskOf(item.data))
  );
  const search = createSearchState({
    surface: () => 'calendar.tasks.picker',
    text,
    enabled: () => enabled() && !!userId(),
    keepRowsWhileSearching: () => true,
    buildRequest: ({ query, matchType }) =>
      sidebarTaskSearchRequest({ query, matchType, userId: userId() }),
  });
  const found = createMemo(() =>
    search
      .data()
      .filter(isTaskEntity)
      .filter((task) => !isTaskClosed(task))
      .map(calendarTaskOf)
  );
  const searching = () => search.isLoading() || search.isSettling();
  const tasks = createMemo(() =>
    typed()
      ? sidebarTaskResults(suggested(), found(), text(), !searching())
      : suggested()
  );
  usePending('calendar.tasks.search', () =>
    typed() ? searching() : recents.isLoading()
  );
  return {
    tasks,
    loading: () =>
      typed() ? searching() && tasks().length === 0 : recents.isLoading(),
    error: () => (typed() ? search.error() : undefined),
    hasMore: () => typed() && search.hasNextPage(),
    loadingMore: () => typed() && search.isFetchingNextPage(),
    loadMore: async () => {
      if (typed()) await search.fetchNextPage();
    },
    refetch: async () => {
      if (typed()) await search.refetch();
    },
  };
}
