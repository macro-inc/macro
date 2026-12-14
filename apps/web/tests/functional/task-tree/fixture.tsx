// The real layout switcher and task list over synthetic tasks, and the
// Status board over two. The tasks data source, the split shell around the
// list and HTTP are replaced.
import '../../../src/index.css';
import { CreateContextProvider } from '@app/features/command/context/create-context';
import { TasksControls } from '@app/features/tasks-view/components/TasksControls';
import {
  TASK_BUILTIN_COLUMNS,
  taskPropertyColumnId,
} from '@app/features/tasks-view/core/task-columns';
import { TASK_TREE_DEPTH_ALL } from '@app/features/tasks-view/core/task-tree-expansion';
import type { TasksDataSource } from '@app/features/tasks-view/queries/use-tasks-query';
import { TasksContent } from '@app/features/tasks-view/tasks-content';
import { TasksViewProvider } from '@app/features/tasks-view/tasks-view-context';
import {
  boardEntity,
  boardProperty,
} from '@app/features/tasks-view/tests/task-board-fixture';
import {
  groupSource,
  task,
} from '@app/features/tasks-view/tests/task-tree-source';
import type { TasksViewState } from '@app/features/tasks-view/types';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
} from '@app/lib/split-router';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { PaneScope } from '@app/lib/split-router/solid/pane-scope';
import { taskDetailRoute, tasksSplitRoute } from '@app/routes/routes';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import { ItemDndProvider } from '@components/app/ItemDragAndDrop';
import {
  SplitLayoutContext,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type {
  SplitHandle,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import type { BlockOrchestrator } from '@core/orchestrator';
import { fireAndForget } from '@core/util/fireAndForget';
import type { TaskEntityWithProperties } from '@entity/types/entity';
import type { NotificationSource } from '@notifications';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { TagSetsProvider } from '@property/tags/tag-sets-context';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { MutationUndoProvider } from '@queries/undo';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createMemo, createRoot, createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import {
  ABSENT_PARENT,
  CUSTOM_PROPERTIES,
  STAGE_DESIGN,
  TASK_PEOPLE,
} from './data';

// The spec serves the flags a URL stands for (`routeFixtureFlags` in
// `flags.ts`): `?columns` is a person with the columns flag. `?layout=tree`
// is a stored Tree layout, as a saved view or a link gives it; `?more=8` adds
// eight top-level tasks, `more-1` to `more-8`, for a drag over many rows.
// `?layout=board` is the Status board, for a signed-in viewer who can edit
// its cards. `?tasks=500` lists that many flat tasks instead, `task-1` to
// `task-500`. `?people` gives the tasks creators and assignees
// (`TASK_PEOPLE`). `?theme=light` draws the light theme; dark is the default.
const search = new URLSearchParams(location.search);
applyTheme(search.get('theme') === 'light' ? 'Macro Light' : 'Macro Dark');
const taskCount = Number(search.get('tasks'));

// `parent` is at the Design stage, a value for the Stage column.
const parent = task('parent');
const stage = boardProperty(
  CUSTOM_PROPERTIES[0].id,
  { type: 'SelectOption', value: [STAGE_DESIGN.id] },
  'SELECT_STRING'
);
parent.properties = [
  {
    ...stage,
    definition: {
      ...stage.definition,
      display_name: CUSTOM_PROPERTIES[0].name,
      is_system: false,
    },
  },
];

// In the order the list layout shows them. The tree layout nests them:
// parent > (child-two, child-one > grandchild), then orphan.
const FIXTURE_TASKS = [
  task('grandchild', 'child-one'),
  task('child-two', 'parent'),
  parent,
  task('orphan', ABSENT_PARENT),
  task('child-one', 'parent'),
  ...Array.from({ length: Number(search.get('more') ?? 0) }, (_, index) =>
    task(`more-${index + 1}`)
  ),
];
const TASKS = search.has('people')
  ? FIXTURE_TASKS.map((shown): TaskEntityWithProperties => {
      const people = TASK_PEOPLE[shown.id];
      if (!people) return shown;
      const assignees = boardProperty(SYSTEM_PROPERTY_IDS.ASSIGNEES, {
        type: 'EntityReference',
        value: people.assignees.map((id) => ({
          entity_id: id,
          entity_type: 'USER',
        })),
      });
      return {
        ...shown,
        ownerId: people.creator,
        properties: [
          ...(shown.properties ?? []),
          {
            ...assignees,
            definition: {
              ...assignees.definition,
              display_name: 'Assignees',
              specific_entity_type: 'USER' as const,
            },
          },
        ],
      };
    })
  : FIXTURE_TASKS;
const [tasks, setTasks] = createSignal(
  taskCount > 0
    ? Array.from({ length: taskCount }, (_, index) => task(`task-${index + 1}`))
    : TASKS
);

// The real list shows a saved Parent task at once, from its cache, while the
// save is on its way. Here the list's source does, when the save is sent.
const sendRequest = window.fetch;
window.fetch = (input, init) => {
  const body = typeof init?.body === 'string' ? init.body : '';
  if (body.includes('SetEntityProperty')) {
    const { entityId, value } = JSON.parse(body).variables.input;
    // The fixture's Parent task holds a list, so a save sends a list of one.
    const parentId: string | undefined = (
      value?.entityReference ?? value?.multiEntityReference?.[0]
    )?.entityId;
    setTasks((shown) =>
      shown.map((shownTask) =>
        shownTask.id === entityId ? task(entityId, parentId) : shownTask
      )
    );
  }
  return sendRequest(input, init);
};

const layoutParam = search.get('layout');
const layout: TasksViewState['layout'] =
  layoutParam === 'tree' || layoutParam === 'board' ? layoutParam : 'list';

// The board's tasks and their Status.
const [statuses, setStatuses] = createSignal<Record<string, string>>({
  first: PROPERTY_OPTION_IDS.STATUS.NOT_STARTED,
  second: PROPERTY_OPTION_IDS.STATUS.NOT_STARTED,
});
if (layout === 'board') {
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: 'viewer',
    email: 'viewer@example.com',
    authenticated: true,
  });
}

/**
 * Shows a task under another Status, as the cache's prediction does once a
 * save starts. The test calls it while it holds the save's request.
 */
(
  window as Window & { setTaskStatus?: (id: string, status: string) => void }
).setTaskStatus = (id, status) =>
  setStatuses((current) => ({ ...current, [id]: status }));

function statusProperty(status: string) {
  const property = boardProperty(
    SYSTEM_PROPERTY_IDS.STATUS,
    { type: 'SelectOption', value: [status] },
    'SELECT_STRING'
  );
  return {
    ...property,
    definition: { ...property.definition, display_name: 'Status' },
  };
}

/** The board's rows, each in its Status's group, as the tasks data source gives them. */
function boardSource(): TasksDataSource {
  const rows = createMemo(() =>
    Object.entries(statuses()).map(([id, status]) => ({
      kind: 'entity' as const,
      id: `row:${id}`,
      entity: boardEntity(id, [statusProperty(status)]),
      groupId: status,
    }))
  );
  return {
    items: rows,
    boardRows: rows,
    isLoading: () => false,
    isFetching: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    refresh: async () => {},
    hasMore: () => false,
    loadMore: async () => {},
    loadMoreGroup: async () => {},
    sortsSearchResults: false,
  };
}

// `?columns=8` is a stored layout of that many columns: the built-in ones,
// then the custom properties. Tags and Parent task come last, so each count
// the specs use keeps the columns it had before those two existed.
const LATER_BUILTIN_COLUMNS: readonly string[] = ['tags', 'parentTask'];
const columnCount = Number(search.get('columns'));
const columns =
  columnCount > 0
    ? [
        ...TASK_BUILTIN_COLUMNS.filter(
          ({ id }) => !LATER_BUILTIN_COLUMNS.includes(id)
        ).map((column) => ({ id: column.id })),
        ...CUSTOM_PROPERTIES.map(({ id }) => ({
          id: taskPropertyColumnId(id),
        })),
        ...LATER_BUILTIN_COLUMNS.map((id) => ({ id })),
      ].slice(0, columnCount)
    : undefined;

// `?columns=0` is a signed-in person with no stored layout, for the columns
// flag: the device keeps a column layout, and the property definitions are
// read, only for a signed-in person.
if (search.has('columns')) {
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: 'macro|viewer@example.com',
    authenticated: true,
  });
}

// The list and board read only these parts of the split shell and the
// notification feed.
const manager: Partial<SplitManager> = {
  registerOpenViews: () => () => {},
  findOpenView: () => undefined,
  returnFocus: () => {},
  splits: () => [],
  getSplitByContent: () => undefined,
  canAppendSplit: () => false,
  createPopoverSplit: () => undefined,
  // A touch sheet asks which pane it opened over.
  activeSplitId: () => undefined,
};
const handle: Partial<SplitHandle> = {
  content: () => ({ type: 'component', id: 'tasks' }),
  currentEntryState: () => undefined,
  registerEntryStateCaptor: () => () => {},
};
const notifications: Partial<NotificationSource> = {
  notificationsByEntity: () => ({}),
  mutedEntities: () => [],
  mutePreferences: () => new Map(),
  _notificationsQuery: {
    isStarted: false,
  } as NotificationSource['_notificationsQuery'],
};

const router = createRoot(() =>
  createSplitRouter({
    routes: {
      definitions: [{ ...tasksSplitRoute, children: [taskDetailRoute] }],
      defaultRoute: () => ({
        matches: [{ id: tasksSplitRoute.id, params: {} }],
      }),
    },
    history: createMemoryHistory('/tasks'),
    paneStore: createMemoryPaneStore(),
    policy: {
      placeNewPane: () => ({ insertAt: 0 }),
      closeAction: () => ({ type: 'keep' }),
      activate: () => {},
    },
  })
);

function TaskTreeFixture() {
  useHotKeyRoot();
  const [attachSplit, scopeId] = useHotkeyDOMScope('tasks-split');
  const panel: Partial<SplitPanelContextType> = {
    handle: handle as SplitHandle,
    splitHotkeyScope: scopeId,
    isPanelActive: () => true,
    replaceOwnedSlot: (_name, factory) => factory(),
    panelRef: () => null,
  };
  return (
    <div ref={(element) => attachGlobalDOMScope(element)}>
      <div
        ref={attachSplit}
        tabIndex={-1}
        class="flex h-screen flex-col bg-panel text-ink"
      >
        <QueryClientProvider client={queryClient}>
          <AnalyticsContextProvider>
            <PosthogProvider>
              <UserContextProvider>
                <EmailLinksContextProvider>
                  <GlobalAppStateProvider
                    notificationSource={notifications as NotificationSource}
                    blockOrchestrator={{} as BlockOrchestrator}
                  >
                    <SplitRouterProvider router={router}>
                      <PaneScope pane={router.panes()[0]!}>
                        <SplitLayoutContext.Provider
                          value={{ manager: manager as SplitManager }}
                        >
                          <SplitPanelContext.Provider
                            value={panel as SplitPanelContextType}
                          >
                            <MutationUndoProvider>
                              <TagSetsProvider tagSets={() => []}>
                                <TasksViewProvider
                                  initialState={{
                                    layout,
                                    groupBy: 'status',
                                    columns,
                                    // The specs read every level of the tree.
                                    treeDepth: TASK_TREE_DEPTH_ALL,
                                  }}
                                  sourceFactory={(_state, options) =>
                                    layout === 'board'
                                      ? boardSource()
                                      : groupSource(tasks, options)
                                  }
                                >
                                  <header class="flex items-center justify-end gap-2 p-2">
                                    <TasksControls />
                                  </header>
                                  <CreateContextProvider
                                    focusedPaneId={() => undefined}
                                  >
                                    <ItemDndProvider>
                                      <TasksContent />
                                    </ItemDndProvider>
                                  </CreateContextProvider>
                                </TasksViewProvider>
                              </TagSetsProvider>
                            </MutationUndoProvider>
                          </SplitPanelContext.Provider>
                        </SplitLayoutContext.Provider>
                      </PaneScope>
                    </SplitRouterProvider>
                  </GlobalAppStateProvider>
                </EmailLinksContextProvider>
              </UserContextProvider>
            </PosthogProvider>
          </AnalyticsContextProvider>
        </QueryClientProvider>
      </div>
    </div>
  );
}

async function mount() {
  setGlobalSplitManager(manager as SplitManager);
  await router.ready;
  const root = document.getElementById('root');
  if (!root) throw new Error('Missing fixture root');
  render(() => <TaskTreeFixture />, root);
}
fireAndForget(mount(), 'task tree fixture');
