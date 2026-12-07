import { createSearchState } from '@app/features/soup/search/create-search-state';
import { DEFAULT_TASK_FACET_SELECTION } from '@app/features/tasks-view/filters/task-facets';
import { taskMatchesView } from '@app/features/tasks-view/filters/task-predicates';
import { buildTaskSearchRequest } from '@app/features/tasks-view/queries/task-search';
import { usePending } from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import { isTaskEntity } from '@entity';
import { type Accessor, createMemo } from 'solid-js';
import { calendarTaskOf } from '../utils/calendar-task-entity';
import { useCalendarTasksFlag } from './use-calendar-ui-flag';

/** Search uses the Tasks view's indexed search and assignment/status filters. */
export function useSidebarTaskSearch(text: Accessor<string>) {
  const userId = useUserId();
  const enabled = useCalendarTasksFlag();
  const typed = () => text().trim().length > 0;
  const context = () => ({
    tab: 'my-tasks' as const,
    userId: userId(),
    facets: DEFAULT_TASK_FACET_SELECTION,
    dueDate: { hasDate: false },
  });
  const search = createSearchState({
    surface: () => 'calendar.tasks.picker',
    text,
    enabled: () => enabled() && !!userId(),
    keepRowsWhileSearching: () => true,
    buildRequest: ({ query, matchType }) => {
      const request = buildTaskSearchRequest({
        ...context(),
        query,
        matchType,
      });
      return {
        ...request,
        params: { ...request.params, page_size: 20 },
        body: { ...request.body, search_on: 'name' },
      };
    },
  });
  const found = createMemo(() =>
    search
      .data()
      .filter(isTaskEntity)
      .filter((task) => taskMatchesView(task, context()))
      .map(calendarTaskOf)
  );
  const loading = () => typed() && (search.isLoading() || search.isSettling());
  usePending('calendar.tasks.search', loading);
  return {
    tasks: () => (typed() ? found() : []),
    loading,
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
