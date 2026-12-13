import { columnLayoutSchema } from '@app/components/list/columns/column-layout';
import { createCollapsedSidebarSectionsStorage } from '@app/components/view-shell';
import { normalizeFacetSelection } from '@app/features/soup';
import type {
  MakePersistedStateOptions,
  PersistenceStorage,
} from '@app/lib/persistence';
import {
  createEntryPersistenceStorage,
  type EntryPersistenceHandle,
} from '@components/app/split-layout/entry-persistence';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import type { Accessor } from 'solid-js';
import { z } from 'zod';
import { TASK_TAB_IDS } from './core/task-navigation';
import { DEFAULT_TASK_FACET_SELECTION } from './filters/task-facets';
import type { TasksViewState } from './types';

export const TASKS_ENTRY_STATE_KEY = 'tasks.view';
export const TASKS_LIST_ENTRY_STATE_KEY = 'tasks.listState';

const taskTabSchema = z.enum(TASK_TAB_IDS).catch('my-tasks');

const taskGroupBySchema = z.enum([
  'none',
  'status',
  'priority',
  'assignee',
  'project',
  'date',
  'due_date',
  'start_date',
]);

const taskSortSchema = z.array(
  z.object({
    id: z.enum([
      'updated_at',
      'created_at',
      'viewed_at',
      'title',
      'status',
      'priority',
      'due_date_earliest',
      'due_date_latest',
      'start_date_earliest',
      'start_date_latest',
    ]),
    reversed: z.boolean().optional(),
  })
);

const taskFacetsSchema = z.record(z.string(), z.array(z.string()));

const taskDateRangeSchema = z
  .object({
    type: z.literal('range'),
    start: z.iso.date().optional(),
    end: z.iso.date().optional(),
  })
  .refine(
    (range) =>
      Boolean(range.start || range.end) &&
      (!range.start || !range.end || range.start <= range.end)
  );

const taskDueDateFilterSchema = z.union([
  z.object({
    type: z.enum([
      'overdue',
      'today',
      'tomorrow',
      'next_7_days',
      'later',
      'has_due_date',
      'no_due_date',
    ]),
  }),
  taskDateRangeSchema,
]);

const taskStartDateFilterSchema = z.union([
  z.object({
    type: z.enum([
      'started',
      'today',
      'tomorrow',
      'next_7_days',
      'later',
      'has_start_date',
      'no_start_date',
    ]),
  }),
  taskDateRangeSchema,
]);

const tasksEntryStateSchemaWithDefaults = z.object({
  version: z.literal(1).default(1),
  layout: z
    .enum(['list', 'board', 'gantt', 'tree'])
    .catch('list')
    .default('list'),
  tab: taskTabSchema.default('my-tasks'),
  search: z.string().default(''),
  groupBy: taskGroupBySchema.default('priority'),
  sort: taskSortSchema.default([{ id: 'updated_at' }]),
  facets: taskFacetsSchema.default(
    normalizeFacetSelection(DEFAULT_TASK_FACET_SELECTION)
  ),
  dueDate: taskDueDateFilterSchema.optional().catch(undefined),
  startDate: taskStartDateFilterSchema.optional().catch(undefined),
  collapsedGroupIds: z.array(z.string()).default([]),
  collapsedTaskIds: z.array(z.string()).default([]),
  expandedTaskIds: z.array(z.string()).default([]),
  treeDepth: z.number().int().min(1).max(99).optional().catch(undefined),
});

type TasksEntryState = z.infer<typeof tasksEntryStateSchemaWithDefaults>;

const DEFAULT_TASKS_ENTRY_STATE = {
  version: 1,
  layout: 'list',
  tab: 'my-tasks',
  search: '',
  groupBy: 'priority',
  sort: [{ id: 'updated_at' }],
  facets: normalizeFacetSelection(DEFAULT_TASK_FACET_SELECTION),
  collapsedGroupIds: [],
  collapsedTaskIds: [],
  expandedTaskIds: [],
  treeDepth: undefined,
  dueDate: undefined,
  startDate: undefined,
} satisfies TasksEntryState;

const tasksListStateSchemaWithDefaults = z.object({
  version: z.literal(1).default(1),
  focusKey: z.string().optional(),
  scrollOffset: z.number().finite().default(0),
});

type TasksListEntryState = z.infer<typeof tasksListStateSchemaWithDefaults>;

export type TasksListStateSnapshot = {
  focusKey: TasksListEntryState['focusKey'];
  scrollOffset: TasksListEntryState['scrollOffset'];
};

export const DEFAULT_TASKS_LIST_STATE: TasksListStateSnapshot = {
  focusKey: undefined,
  scrollOffset: 0,
};

function selectEntryState(state: TasksViewState): TasksEntryState {
  return {
    version: 1,
    layout: state.layout,
    tab: state.savedViewActive ? 'my-tasks' : state.tab,
    search: state.savedViewActive ? '' : state.search,
    groupBy: state.groupBy,
    sort: state.sort.map((item) => ({ ...item })),
    facets: normalizeFacetSelection(
      state.savedViewActive ? DEFAULT_TASK_FACET_SELECTION : state.facets
    ),
    collapsedGroupIds: [...state.collapsedGroupIds],
    collapsedTaskIds: [...state.collapsedTaskIds],
    expandedTaskIds: [...(state.expandedTaskIds ?? [])],
    treeDepth: state.treeDepth,
    dueDate:
      !state.savedViewActive && state.dueDate
        ? { ...state.dueDate }
        : undefined,
    startDate:
      !state.savedViewActive && state.startDate
        ? { ...state.startDate }
        : undefined,
  };
}

function createTasksEntryStorage(options: {
  handle: EntryPersistenceHandle;
  restore: boolean;
  scopeKey?: string;
}): PersistenceStorage<TasksViewState> {
  return createEntryPersistenceStorage({
    handle: options.handle,
    key: options.scopeKey
      ? `${TASKS_ENTRY_STATE_KEY}:${options.scopeKey}`
      : TASKS_ENTRY_STATE_KEY,
    restore: (current, stored) => {
      if (!options.restore) return undefined;

      const result = tasksEntryStateSchemaWithDefaults.safeParse(stored);
      const restored = result.success ? result.data : DEFAULT_TASKS_ENTRY_STATE;
      return {
        ...current,
        layout: restored.layout,
        tab: restored.tab,
        search: restored.search,
        groupBy: restored.groupBy,
        sort: restored.sort.map((item) => ({ ...item })),
        facets: normalizeFacetSelection(restored.facets),
        dueDate: restored.dueDate,
        startDate: restored.startDate,
        collapsedGroupIds: [...restored.collapsedGroupIds],
        collapsedTaskIds: [...restored.collapsedTaskIds],
        expandedTaskIds: [...restored.expandedTaskIds],
        treeDepth: restored.treeDepth,
      };
    },
    select: selectEntryState,
  });
}

/**
 * Persists the column layout per user on this device. Every task list shares
 * it. It is a preference, so it stays out of the entry snapshot. A missing or
 * invalid value restores as no layout.
 */
function createTaskColumnsStorage(
  userId: Accessor<string | undefined>
): PersistenceStorage<TasksViewState> {
  const storage = createUserScopedStorage('macro:tasks:columns:v1');
  let previous: string | undefined;

  const serialize = (state: TasksViewState): string | undefined =>
    state.columns && JSON.stringify(state.columns);

  const parse = (raw: string): TasksViewState['columns'] => {
    try {
      return columnLayoutSchema.safeParse(JSON.parse(raw)).data;
    } catch {
      return undefined;
    }
  };

  return {
    restore: (current) => {
      const id = userId();
      if (!id) return undefined;

      const raw = storage.read(id);
      if (raw === null) return undefined;

      const columns = parse(raw);
      return columns && { ...current, columns };
    },
    initialize: (current) => {
      previous = serialize(current);
    },
    // Only a changed layout is written, so a list that never edits its
    // columns does not overwrite another list's newer layout.
    write: (current) => {
      const id = userId();
      if (!id) return;

      const serialized = serialize(current);
      if (serialized === previous) return;

      previous = serialized;
      if (serialized === undefined) storage.remove(id);
      else storage.write(id, serialized);
    },
  };
}

export function createTasksListEntryStorage(
  handle: EntryPersistenceHandle,
  scopeKey?: string
): PersistenceStorage<TasksListStateSnapshot> {
  return createEntryPersistenceStorage({
    handle,
    key: scopeKey
      ? `${TASKS_LIST_ENTRY_STATE_KEY}:${scopeKey}`
      : TASKS_LIST_ENTRY_STATE_KEY,
    restore: (current, stored) => {
      const result = tasksListStateSchemaWithDefaults.safeParse(stored);
      const restored = result.success ? result.data : DEFAULT_TASKS_LIST_STATE;

      return {
        ...current,
        focusKey: restored.focusKey,
        scrollOffset: restored.scrollOffset,
      };
    },
    select: (state): TasksListEntryState => ({
      version: 1,
      ...(state.focusKey === undefined ? {} : { focusKey: state.focusKey }),
      scrollOffset: state.scrollOffset,
    }),
  });
}

export type CreateTasksViewPersistenceOptions = {
  handle: EntryPersistenceHandle;
  userId: Accessor<string | undefined>;
  restoreEntryState?: boolean;
  restorePreferences?: boolean;
  scopeKey?: string;
};

/** Persists Tasks navigation and the user-level sidebar and column preferences. */
export function createTasksViewPersistence(
  options: CreateTasksViewPersistenceOptions
): MakePersistedStateOptions<TasksViewState> {
  return {
    storages: [
      createCollapsedSidebarSectionsStorage({
        key: 'macro:tasks:preferences:v1',
        userId: options.userId,
        restore: options.restorePreferences ?? true,
      }),
      createTaskColumnsStorage(options.userId),
      createTasksEntryStorage({
        handle: options.handle,
        restore: options.restoreEntryState ?? true,
        scopeKey: options.scopeKey,
      }),
    ],
  };
}
