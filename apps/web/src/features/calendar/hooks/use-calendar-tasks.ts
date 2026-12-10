import type { FacetSelection } from '@app/features/soup/filters/facets';
import { sortTasks } from '@app/features/tasks-view/constants';
import { DEFAULT_TASK_FACET_SELECTION } from '@app/features/tasks-view/filters/task-facets';
import {
  type TaskViewContext,
  taskMatchesView,
} from '@app/features/tasks-view/filters/task-predicates';
import { buildFlatTaskSoupInput } from '@app/features/tasks-view/queries/task-query';
import { usePending } from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import { deepEqual } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { type EntityData, isTaskEntity } from '@entity';
import { buildGraphqlEntitiesSoupInput } from '@queries/soup/graphql/entity-input';
import { type SoupEntityFilter, useSoupItemsQuery } from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { addDays } from 'date-fns';
import { type Accessor, createEffect, createMemo } from 'solid-js';
import { type CalendarTaskRange, dueWindowState } from '../core/calendar-task';
import type { SidebarTaskQuery } from '../primitives/create-sidebar-tasks';
import {
  createCalendarTaskDues,
  type DueWindowSource,
} from '../primitives/create-tasks-due-in-range';
import {
  type CalendarTaskItem,
  calendarTaskOf,
} from '../utils/calendar-task-entity';
import type { CalendarTaskSurface } from './use-calendar-task-actions';
import { useCalendarTasksFlag } from './use-calendar-ui-flag';

/**
 * Due flags show every task on its day except a canceled one. The window asks
 * for every status and drops canceled tasks here: a status list in the query
 * lets Postgres start from the status index, which holds nearly every task,
 * instead of from my assignments.
 */
const DUE_FLAG_FACETS: FacetSelection = {};

/**
 * A whole day stored at 00:00 UTC reads as either side of the viewer's
 * midnight until every reader places it the same way, so each window asks a
 * day past both ends and the page keeps the tasks whose day it shows.
 */
const WINDOW_PADDING_DAYS = 1;
/** Rows a due window reads at a time; it reads on until it has them all. */
const WINDOW_LIMIT = 500;
/** The side panel shows five rows, then the rest a page at a time. */
const SIDE_PANEL_PAGE = 20;

const OPEN_TASK_SORT = [{ id: 'due_date_earliest' as const }];

function viewContext(
  userId: string,
  facets: FacetSelection,
  window?: CalendarTaskRange
): TaskViewContext {
  return {
    tab: 'my-tasks',
    userId,
    facets,
    dueDate: window
      ? {
          dateRange: {
            start: addDays(window.start, -WINDOW_PADDING_DAYS).toISOString(),
            end: addDays(window.end, WINDOW_PADDING_DAYS).toISOString(),
          },
        }
      : undefined,
  };
}

/** The list's own membership, for rows the cache inserts into it. */
function calendarTaskFilter(
  context: TaskViewContext,
  ids?: readonly string[]
): SoupEntityFilter {
  const included = ids ? new Set(ids) : undefined;
  return (entity) =>
    isTaskEntity(entity) &&
    taskMatchesView(entity, context) &&
    (!included || included.has(entity.id));
}

function withTaskIdFilter(
  input: SoupInitialInput,
  ids: readonly string[]
): SoupInitialInput {
  const lookup = buildGraphqlEntitiesSoupInput(
    ids.map((entityId) => ({ entityType: 'TASK', entityId }))
  );
  const documentFilter =
    lookup && 'initial' in lookup
      ? lookup.initial?.filters?.documentFilter
      : undefined;
  if (!documentFilter) return input;
  return {
    ...input,
    filters: {
      ...input.filters,
      documentFilter: {
        and: {
          left: input.filters!.documentFilter!,
          right: documentFilter,
        },
      },
    },
  };
}

function soupInput(
  context: TaskViewContext,
  limit?: number,
  ids?: readonly string[]
): SoupInitialInput {
  const input = buildFlatTaskSoupInput({
    tab: context.tab,
    userId: context.userId,
    facets: context.facets,
    groupBy: 'none',
    sort: OPEN_TASK_SORT,
    dueDate: context.dueDate,
  });
  const scoped = ids ? withTaskIdFilter(input, ids) : input;
  return limit ? { ...scoped, limit } : scoped;
}

function calendarTasksOf(
  entities: readonly EntityData[],
  context: TaskViewContext
): CalendarTaskItem[] {
  const tasks = entities.filter(isTaskEntity);
  return sortTasks(
    tasks.filter((task) => taskMatchesView(task, context)),
    OPEN_TASK_SORT
  ).map(calendarTaskOf);
}

/**
 * My open tasks for the calendar's side panel, soonest due first, then the
 * ones with no due date.
 */
export function useCalendarOpenTasks(
  options: Accessor<SidebarTaskQuery> = () => ({})
) {
  const enabled = useCalendarTasksFlag();
  const userId = useUserId();
  const context = createMemo(() => {
    const id = userId();
    const requested = options();
    return enabled() &&
      id &&
      requested.enabled !== false &&
      requested.ids?.length !== 0
      ? {
          ...viewContext(id, DEFAULT_TASK_FACET_SELECTION),
          tab: requested.ids ? ('team-tasks' as const) : ('my-tasks' as const),
          dueDate: requested.dueDate,
        }
      : undefined;
  });
  const filter = createMemo(() => {
    const current = context();
    return current ? calendarTaskFilter(current, options().ids) : undefined;
  });
  const query = useSoupItemsQuery(
    () => {
      const current = context();
      if (!current) return undefined;
      const { ids } = options();
      // Undated tasks all have a null due-sort key; updated-at is its existing
      // tiebreaker and avoids joining a property that cannot have a value here.
      const undated =
        current.dueDate &&
        'hasDate' in current.dueDate &&
        !current.dueDate.hasDate;
      const input = buildFlatTaskSoupInput({
        ...current,
        groupBy: 'none',
        sort: undated ? [{ id: 'updated_at' }] : OPEN_TASK_SORT,
      });
      const scoped = ids ? withTaskIdFilter(input, ids) : input;
      return {
        ...scoped,
        limit: options().pageSize ?? SIDE_PANEL_PAGE,
      };
    },
    () => {
      const current = context();
      return {
        enabled: current !== undefined,
        ignoresNotifications: true,
        meta: current ? { itemFilter: filter() } : undefined,
      };
    }
  );
  usePending(
    'calendar.tasks.load',
    () => context() !== undefined && query.isPending,
    {
      'calendar.tasks.surface': 'sidebar',
    }
  );
  const owned = createMemo<{ userId?: string; tasks: CalendarTaskItem[] }>(
    (previous) => {
      const current = context();
      const id = userId();
      if (!current) return { tasks: [] };
      if (query.isPending) {
        return previous.userId === id ? previous : { userId: id, tasks: [] };
      }
      return {
        userId: id,
        tasks: calendarTasksOf(
          (query.data?.entities ?? []).filter(filter() ?? (() => false)),
          current
        ),
      };
    },
    { tasks: [] }
  );
  const tasks = () => owned().tasks;
  return {
    tasks,
    loading: () =>
      context() !== undefined && query.isPending && tasks().length === 0,
    error: () =>
      !context() || query.isFetchNextPageError ? null : query.error,
    hasMore: () => context() !== undefined && query.hasNextPage,
    loadingMore: () => context() !== undefined && query.isFetchingNextPage,
    loadMore: () => (context() ? query.fetchNextPage() : Promise.resolve()),
    refetch: () => (context() ? query.refetch() : Promise.resolve()),
  };
}

const sameWindow = (
  left: CalendarTaskRange | undefined,
  right: CalendarTaskRange | undefined
) =>
  left?.start.getTime() === right?.start.getTime() &&
  left?.end.getTime() === right?.end.getTime();

function useDueWindowQuery(
  window: Accessor<CalendarTaskRange | undefined>,
  userId: Accessor<string | undefined>,
  ids?: Accessor<readonly string[]>
): DueWindowSource<CalendarTaskItem> {
  const requestedIds = createMemo(
    () => (ids ? [...new Set(ids())].sort() : undefined),
    undefined,
    { equals: deepEqual }
  );
  const context = createMemo(() => {
    const id = userId();
    const current = window();
    const restricted = requestedIds();
    if (!id || !current || restricted?.length === 0) return undefined;
    return {
      ...viewContext(id, DUE_FLAG_FACETS, current),
      tab: restricted ? ('team-tasks' as const) : ('my-tasks' as const),
    };
  });
  const filter = createMemo(() => {
    const current = context();
    return current ? calendarTaskFilter(current, requestedIds()) : undefined;
  });
  const query = useSoupItemsQuery(
    () => {
      const current = context();
      if (!current) return undefined;
      const restricted = requestedIds();
      return soupInput(
        current,
        restricted ? restricted.length : WINDOW_LIMIT,
        restricted
      );
    },
    () => {
      const current = context();
      return {
        enabled: current !== undefined,
        ignoresNotifications: true,
        meta: current ? { itemFilter: filter() } : undefined,
      };
    }
  );
  const state = () =>
    context() === undefined ? undefined : dueWindowState(query);
  const failed = () => state() === 'failed';
  createEffect(() => {
    if (state() === 'more' && !query.isFetching)
      fireAndForget(query.fetchNextPage(), 'calendar.tasks');
  });
  // Keep already-loaded chunk tasks visible while a resized chunk loads for
  // the same viewer and window, filtering out any removed id immediately.
  const owned = createMemo<{
    userId?: string;
    window?: CalendarTaskRange;
    tasks?: CalendarTaskItem[];
  }>((previous) => {
    const current = context();
    const matches = filter();
    const currentWindow = window();
    const restricted = requestedIds();
    if (!current || !matches) return {};

    const currentState = state();
    if (currentState === 'ready') {
      return {
        userId: current.userId,
        window: currentWindow,
        tasks: calendarTasksOf(
          (query.data?.entities ?? []).filter(matches),
          current
        ).filter((task) => !task.canceled),
      };
    }

    if (
      restricted &&
      currentState !== 'failed' &&
      previous.userId === current.userId &&
      sameWindow(previous.window, currentWindow) &&
      previous.tasks
    ) {
      const allowed = new Set(restricted);
      return {
        ...previous,
        tasks: previous.tasks.filter((task) => allowed.has(task.id)),
      };
    }

    return { userId: current.userId, window: currentWindow };
  }, {});
  return {
    active: () => context() !== undefined,
    tasks: () => owned().tasks,
    failed,
  };
}

/**
 * Tasks in the calendar's Tasks list due on the days of a calendar page, for
 * their due flags: the viewer's own tasks plus chunked by-id reads for
 * hand-added and planned tasks. Pages read the shared windows covering them,
 * so neighbouring pages reuse one read. Nothing shows until every primary
 * window covering the page has answered in full; extra reads merge in without
 * delaying or blanking my own flags.
 */
export function useCalendarTaskDues(
  range: Accessor<CalendarTaskRange | undefined>,
  surface: CalendarTaskSurface,
  extraIds?: Accessor<readonly string[]>
) {
  const enabled = useCalendarTasksFlag();
  const userId = useUserId();
  const dues = createCalendarTaskDues({
    range,
    enabled,
    extraIds,
    readWindow: (window, ids) => useDueWindowQuery(window, userId, ids),
  });
  usePending('calendar.tasks.load', dues.pending, {
    'calendar.tasks.surface': surface,
  });
  return dues;
}
