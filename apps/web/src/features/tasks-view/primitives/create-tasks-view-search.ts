import { normalizeFacetSelection } from '@app/features/soup/filters/facets';
import { beginInteraction } from '@app/observability/flow';
import { type Accessor, createEffect, on } from 'solid-js';
import { produce, type SetStoreFunction, type Store } from 'solid-js/store';
import { isTaskDateSort, TASK_DEFAULT_GROUP_BY } from '../constants';
import { DEFAULT_TASK_FACET_SELECTION } from '../filters/task-facets';
import { taskSoupSortMethod } from '../queries/task-query';
import type { TasksTabSearchParams } from '../tasks-tab-search';
import type { TaskSortId, TasksTab, TasksViewState } from '../types';

/** Coordinates one host's URL controls without knowing its route or namespace. */
export function createTasksViewSearch(options: {
  state: Store<TasksViewState>;
  setState: SetStoreFunction<TasksViewState>;
  search: TasksTabSearchParams;
  setSearch: (
    patch: Partial<TasksTabSearchParams>,
    options?: { history: 'replace' }
  ) => void;
  tab: Accessor<TasksTab>;
  enabled: boolean;
  nonListLayoutsEnabled?: Accessor<boolean>;
}) {
  const { state, search } = options;
  // Missing URL controls restore the entry snapshot, not the latest selection.
  const entrySort = state.sort.map((item) => ({ ...item }));
  const entryTab = state.tab;
  const entryGroupBy = state.groupBy;
  const entryLayout = state.layout;
  const entryDueDate = state.dueDate ? { ...state.dueDate } : undefined;
  const entryStartDate = state.startDate ? { ...state.startDate } : undefined;

  createEffect(
    on(
      () =>
        [
          options.tab(),
          search.layout,
          search.sort,
          search.sortReversed,
          search.groupBy,
          search.dueDate,
          search.dueStart,
          search.dueEnd,
          search.startDate,
          search.startFrom,
          search.startTo,
          options.nonListLayoutsEnabled?.() ?? true,
          search.savedView,
          state.savedViewActive,
        ] as const,
      ([
        tab,
        layout,
        sort,
        sortReversed,
        groupBy,
        dueDate,
        dueStart,
        dueEnd,
        startDate,
        startFrom,
        startTo,
        nonListLayoutsEnabled,
      ]) => {
        if (!options.enabled) return;
        const savedViewActive = Boolean(
          search.savedView || state.savedViewActive
        );
        const requestedLayout =
          layout ?? (savedViewActive ? state.layout : entryLayout);

        options.setState(
          produce((draft) => {
            if (
              !search.savedView &&
              !draft.savedViewActive &&
              draft.tab !== tab
            ) {
              draft.tab = tab;
              draft.facets = normalizeFacetSelection(
                DEFAULT_TASK_FACET_SELECTION
              );
              draft.collapsedGroupIds = [];
              draft.dueDate = undefined;
              draft.startDate = undefined;
            }

            draft.layout =
              savedViewActive || nonListLayoutsEnabled
                ? requestedLayout
                : 'list';
            draft.groupBy =
              groupBy ??
              (draft.savedViewActive || search.savedView
                ? draft.groupBy
                : tab === entryTab
                  ? entryGroupBy
                  : TASK_DEFAULT_GROUP_BY[tab]);
            const reversed =
              !(sort && isTaskDateSort(sort)) && sortReversed === 'true';
            if (!savedViewActive) {
              draft.sort = sort
                ? [{ id: sort, reversed }]
                : entrySort.map((item) => ({ ...item }));
            } else if (
              sort &&
              (draft.sort[0]?.id !== sort ||
                !!draft.sort[0]?.reversed !== reversed)
            ) {
              draft.sort = [{ id: sort, reversed }];
            }
            if (!savedViewActive) {
              if (dueDate === 'range') {
                const validRange =
                  (dueStart || dueEnd) &&
                  (!dueStart || !dueEnd || dueStart <= dueEnd);
                draft.dueDate = validRange
                  ? { type: 'range', start: dueStart, end: dueEnd }
                  : undefined;
              } else if (dueDate === 'any') {
                draft.dueDate = undefined;
              } else if (dueDate) {
                draft.dueDate = { type: dueDate };
              } else if (tab === entryTab && entryDueDate) {
                draft.dueDate = { ...entryDueDate };
              } else {
                draft.dueDate = undefined;
              }
              if (startDate === 'range') {
                const validRange =
                  (startFrom || startTo) &&
                  (!startFrom || !startTo || startFrom <= startTo);
                draft.startDate = validRange
                  ? { type: 'range', start: startFrom, end: startTo }
                  : undefined;
              } else if (startDate === 'any') {
                draft.startDate = undefined;
              } else if (startDate) {
                draft.startDate = { type: startDate };
              } else if (tab === entryTab && entryStartDate) {
                draft.startDate = { ...entryStartDate };
              } else {
                draft.startDate = undefined;
              }
            }
          })
        );

        if (
          !savedViewActive &&
          !nonListLayoutsEnabled &&
          requestedLayout !== 'list'
        ) {
          options.setSearch({ layout: 'list' }, { history: 'replace' });
        }
      }
    )
  );

  const setState = new Proxy(options.setState, {
    apply(target, thisArg, args: unknown[]) {
      Reflect.apply(target, thisArg, args);
      if (!options.enabled) return;

      if (args[0] === 'layout') {
        if (options.nonListLayoutsEnabled?.() === false) {
          options.setState('layout', 'list');
        }
        options.setSearch({ layout: state.layout });
      }

      if (args[0] === 'groupBy') {
        options.setSearch({ groupBy: state.groupBy });
      }

      if (args[0] === 'dueDate') {
        const filter = state.dueDate;
        options.setSearch({
          dueDate: filter?.type ?? 'any',
          dueStart: filter?.type === 'range' ? filter.start : undefined,
          dueEnd: filter?.type === 'range' ? filter.end : undefined,
        });
      }

      if (args[0] === 'startDate') {
        const filter = state.startDate;
        options.setSearch({
          startDate: filter?.type ?? 'any',
          startFrom: filter?.type === 'range' ? filter.start : undefined,
          startTo: filter?.type === 'range' ? filter.end : undefined,
        });
      }
    },
  });

  /** Toggles the direction when `id` is already the sort, unless `reversed` is given. */
  const setPrimarySort = (id: TaskSortId, reversed?: boolean) => {
    const current = state.sort[0];
    const toggled = current?.id === id ? !current.reversed : false;
    reversed = !isTaskDateSort(id) && (reversed ?? toggled);

    const apply = () => {
      options.setState('sort', [{ id, reversed }]);
      if (!options.enabled) return;
      options.setSearch({
        sort: id,
        sortReversed: reversed ? 'true' : 'false',
      });
    };
    // Only list rows wait for a new order (`TaskList`): an unchanged order, a
    // board or a timeline would time nothing but the click.
    const listed = state.layout === 'list' || state.layout === 'tree';
    const unchanged =
      current?.id === id && Boolean(current.reversed) === reversed;
    if (!listed || unchanged) {
      apply();
      return;
    }
    // Joined by the list's rows flow, so it lasts until rows in the new order
    // are on screen.
    const interaction = beginInteraction('tasks.sort', {
      attributes: {
        'tasks.sort.id': id,
        'tasks.sort.reversed': reversed,
        'soup.sort.method': taskSoupSortMethod(id),
      },
    });
    try {
      apply();
    } finally {
      interaction.end();
    }
  };

  return { setState, setPrimarySort };
}
