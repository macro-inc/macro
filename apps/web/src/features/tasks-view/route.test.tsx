import 'fake-indexeddb/auto';
import {
  claimOf,
  createMemoryHistory,
  createMemoryPaneStore,
  createRoutesManifest,
  createSearchParamsCodec,
  createSplitRouter,
  decodePane,
  formatPanePath,
  routeParams,
} from '@app/lib/split-router';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { PaneScope } from '@app/lib/split-router/solid/pane-scope';
import {
  projectDetailRoute,
  projectTaskRoute,
  taskDetailRoute,
  tasksProjectsRoute,
  tasksSplitRoute,
  tasksTimeRoute,
  tasksTimeTaskRoute,
} from '@app/routes/routes';
import { PROPERTY_OPTION_IDS } from '@property/constants';
import { render } from '@solidjs/testing-library';
import { createEffect, createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { projectClaim } from '../projects/project-content';
import type { SavedView } from '../saved-views/core/saved-view';
import { projectDetailSearch } from './project-detail-search';
import { tasksTabSearchCodec } from './tasks-tab-search';
import {
  type TasksViewContext,
  TasksViewProvider,
  useTasksView,
} from './tasks-view-context';

vi.mock('@property/tags/drop-deleted-tags', () => ({
  useDropDeletedTags: () => {},
}));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

// Keep application services outside the regression; navigation, search, persistence,
// and saved-view reconciliation run through their production implementations.
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    handle: {
      currentEntryState: () => undefined,
      registerEntryStateCaptor: () => () => {},
    },
  }),
  withSplitPanelOwner: (_slot: string, create: () => unknown) => create(),
}));
vi.mock('@app/components/view-shell/use-inline-preview-layout', () => ({
  useInlinePreviewLayout: () => () => true,
}));
const guard = vi.hoisted(() => ({
  select: vi.fn((..._args: unknown[]) => true),
  canSelect: vi.fn((..._args: unknown[]) => true),
}));
vi.mock('@components/app/createPreviewSelectionGuard', () => ({
  createPreviewSelectionGuard: () =>
    Object.assign(guard.select, { canSelect: guard.canSelect }),
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => undefined,
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'viewer',
  useIsAuthenticated: () => () => true,
}));
const flags = vi.hoisted(() => ({ taskTree: true, taskColumns: true }));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: (flag: { key: string }) => () => {
    if (flag.key === 'enable-task-tree') return { enabled: flags.taskTree };
    if (flag.key === 'enable-task-columns')
      return { enabled: flags.taskColumns };
    return { enabled: true };
  },
}));
vi.mock('@property/hooks/useStartDateEnabled', () => ({
  useStartDatesOff: () => () => false,
}));
vi.mock('@property/tags/tag-sets-context', () => ({
  useTagSets: () => () => [],
  useTagSetsReady: () => () => true,
}));

const projectId = '01a0cf92-3101-7e21-9a20-6e21058d20e0';
const manifest = createRoutesManifest({
  definitions: [
    {
      ...tasksSplitRoute,
      children: [
        { ...projectDetailRoute, children: [projectTaskRoute] },
        tasksProjectsRoute,
        { ...tasksTimeRoute, children: [tasksTimeTaskRoute] },
        taskDetailRoute,
      ],
    },
  ],
  defaultRoute: () => ({ matches: [{ id: tasksSplitRoute.id, params: {} }] }),
});

describe('project routes in Tasks', () => {
  it.each(['overview', 'tasks'])(
    'restores the %s section in the Tasks shell and claims the same project',
    (section) => {
      const segments = ['tasks', 'projects', projectId, section];
      const route = decodePane(manifest, segments)!;
      expect(formatPanePath(manifest, route)).toBe(`/${segments.join('/')}`);
      expect(route.matches.map((match) => match.id)).toEqual([
        'view-tasks',
        'tasks-project',
      ]);
      expect(routeParams(route)).toEqual({ projectId, section });
      // The same claim as the initiative block, so either view is reused.
      expect(claimOf(manifest, route)).toBe(projectClaim(projectId));
      const leaf = route.matches.at(-1)!;
      expect(
        manifest.byId
          .get(leaf.id)
          ?.definition.toReference?.(leaf.params, new URLSearchParams())
      ).toEqual({ type: 'initiative', id: projectId });
    }
  );

  it('pushes project sections and restores Overview with pane or browser back', async () => {
    const overviewPath = `/tasks/projects/${projectId}/overview`;
    const tasksPath = `/tasks/projects/${projectId}/tasks`;
    const history = createMemoryHistory(overviewPath);
    const { router, dispose } = createRoot((dispose) => ({
      router: createSplitRouter({
        routes: {
          definitions: [{ ...tasksSplitRoute, children: [projectDetailRoute] }],
          defaultRoute: () => ({
            matches: [{ id: tasksSplitRoute.id, params: {} }],
          }),
        },
        history,
        paneStore: createMemoryPaneStore(),
        policy: {
          placeNewPane: () => ({ insertAt: 0 }),
          closeAction: () => ({ type: 'keep' }),
          activate: () => {},
        },
      }),
      dispose,
    }));
    try {
      await router.ready;
      const pane = router.panes()[0]!;
      const openTasks = () =>
        router.navigatePane(pane, {
          route: projectDetailRoute,
          params: { projectId, section: 'tasks' },
        });
      await openTasks();
      expect(history.entries().map((entry) => entry.path)).toEqual([
        overviewPath,
        tasksPath,
      ]);
      expect(router.history(pane)?.index).toBe(1);

      await router.navigatePane(pane, -1);
      expect(history.read().path).toBe(overviewPath);
      expect(router.history(pane)?.index).toBe(0);

      await openTasks();
      history.back();
      await router.settled();
      expect(history.read().path).toBe(overviewPath);
      expect(router.history(pane)?.index).toBe(0);
      history.forward();
      await router.settled();
      expect(history.read().path).toBe(tasksPath);
      expect(router.history(pane)?.index).toBe(1);
    } finally {
      router.dispose();
      dispose();
    }
  });

  it('retains project ancestry when opening a task and claims the task document', () => {
    const segments = [
      'tasks',
      'projects',
      projectId,
      'tasks',
      'task',
      'task-1',
    ];
    const route = decodePane(manifest, segments)!;
    expect(formatPanePath(manifest, route)).toBe(`/${segments.join('/')}`);
    expect(route.matches.map((match) => match.id)).toEqual([
      'view-tasks',
      'tasks-project',
      'tasks-project-task',
    ]);
    expect(routeParams(route)).toEqual({
      projectId,
      section: 'tasks',
      taskId: 'task-1',
    });
    expect(claimOf(manifest, route)).toBe('block:md:task-1');
  });

  it('keeps My week beside a task opened from it and claims the task document', () => {
    const segments = ['tasks', 'time', 'week', 'task', 'task-1'];
    const route = decodePane(manifest, segments)!;
    expect(formatPanePath(manifest, route)).toBe(`/${segments.join('/')}`);
    expect(route.matches.map((match) => match.id)).toEqual([
      'view-tasks',
      'tasks-time',
      'tasks-time-task',
    ]);
    expect(routeParams(route)).toEqual({ timeView: 'week', taskId: 'task-1' });
    expect(claimOf(manifest, route)).toBe('block:md:task-1');
  });

  it('resolves Time as its view instead of a task named time', () => {
    const route = decodePane(manifest, ['tasks', 'time', 'team'])!;
    expect(route.matches.at(-1)?.id).toBe('tasks-time');
    expect(routeParams(route)).toEqual({ timeView: 'team' });
  });

  it('resolves Projects as a collection instead of a task named projects', () => {
    const route = decodePane(manifest, ['tasks', 'projects'])!;
    expect(route.matches.at(-1)?.id).toBe('tasks-projects');
    expect(routeParams(route)).toEqual({ projectsTab: 'projects' });
  });

  it('restores a discussion target from the project search namespace', () => {
    const codec = createSearchParamsCodec(projectDetailSearch);
    const discussionId = '01a0cf92-3101-7e21-9a20-6e21058d20e1';
    expect(codec.parse(codec.serialize({ discussionId }))).toEqual({
      valid: true,
      value: { discussionId },
    });
  });
});

describe.each([
  ['saved task lists', '/tasks', false],
  ['saved task details', '/tasks/task-1', false],
  ['edited saved task lists', '/tasks', true],
] as const)('leaving %s', (_label, path, edited) => {
  it.each([
    ['my-tasks', 'priority'],
    ['created-by-me', 'status'],
    ['team-tasks', 'priority'],
    ['my-projects', 'status'],
    ['created-projects', 'status'],
    ['projects', 'status'],
  ] as const)(
    'navigates to %s without editing the saved filters',
    async (tab, groupBy) => {
      const record: SavedView = {
        id: '10000000-0000-4000-8000-000000000001',
        ownerId: 'viewer',
        name: 'Saved view',
        sharedTeamId: null,
        revision: 1,
        config: {
          kind: 'tasks',
          version: 1,
          layout: 'board',
          groupBy: 'assignee',
          sort: [{ id: 'created_at', reversed: true }],
          dueDate: { type: 'overdue' },
          startDate: { type: 'started' },
          filters: {
            statusOptionIds: [],
            priorityOptionIds: [PROPERTY_OPTION_IDS.PRIORITY.URGENT],
            assignees: [],
            creators: [],
            tags: [],
          },
        },
      };
      const originalConfig = structuredClone(record.config);
      const history = createMemoryHistory(
        `${path}?s0.tasks.savedView=${record.id}`
      );
      const { router, dispose } = createRoot((dispose) => ({
        router: createSplitRouter({
          routes: {
            definitions: [
              {
                ...tasksSplitRoute,
                children: [taskDetailRoute, tasksProjectsRoute],
              },
            ],
            defaultRoute: () => ({
              matches: [{ id: tasksSplitRoute.id, params: {} }],
            }),
          },
          history,
          paneStore: createMemoryPaneStore(),
          policy: {
            placeNewPane: () => ({ insertAt: 0 }),
            closeAction: () => ({ type: 'keep' }),
            activate: () => {},
          },
        }),
        dispose,
      }));
      let view!: TasksViewContext;
      const dirtyStates: boolean[] = [];
      const Capture = () => {
        view = useTasksView();
        createEffect(() => {
          const selection = view.savedViews?.view();
          if (selection?.kind === 'saved') dirtyStates.push(selection.dirty);
        });
        return null;
      };
      let unmount = () => {};
      try {
        await router.ready;
        const pane = router.panes()[0]!;
        ({ unmount } = render(() => (
          <SplitRouterProvider router={router}>
            <PaneScope pane={pane}>
              <TasksViewProvider
                savedViewSource={() => ({
                  data: () => record,
                  viewerId: () => 'viewer',
                  loading: () => false,
                  error: () => undefined,
                  refresh: async () => {},
                })}
                sourceFactory={() => ({
                  items: () => [],
                  isLoading: () => false,
                  isFetching: () => false,
                  isLoadingMore: () => false,
                  error: () => undefined,
                  refresh: async () => {},
                  hasMore: () => false,
                  loadMore: async () => {},
                  loadMoreGroup: async () => {},
                  sortsSearchResults: false,
                })}
              >
                <Capture />
              </TasksViewProvider>
            </PaneScope>
          </SplitRouterProvider>
        )));
        await router.settled();
        expect(view.savedViews?.view()).toMatchObject({
          kind: 'saved',
          dirty: false,
        });
        expect(view.state.facets.priority).toEqual(['urgent']);

        if (edited) {
          view.setState('facets', { priority: ['low'] });
          view.setState('dueDate', { type: 'today' });
          expect(view.savedViews?.view()).toMatchObject({
            kind: 'saved',
            dirty: true,
          });
        }
        dirtyStates.length = 0;

        view.setTab(tab);
        await router.settled();
        const selected = tasksTabSearchCodec.parse(
          router.entry(pane)?.location.search?.tasks
        );
        expect(selected.value.savedView).toBeUndefined();
        expect(selected.value.tab).toBe(tab);
        expect(view.state.savedViewActive).toBe(false);
        expect(view.state.tab).toBe(tab);
        expect(view.selectedTask()).toBeUndefined();
        expect(view.state.facets.priority).toBeUndefined();
        expect(view.state.dueDate).toBeUndefined();
        expect(view.state.startDate).toBeUndefined();
        expect(view.state.groupBy).toBe(groupBy);
        expect(dirtyStates).not.toContain(true);
        expect(record.config).toEqual(originalConfig);

        await router.navigatePane(pane, -1);
        await router.settled();
        expect(view.savedViews?.view()).toMatchObject({
          kind: 'saved',
          dirty: false,
        });
        expect(view.state.facets.priority).toEqual(['urgent']);
        expect(view.state.dueDate).toEqual({ type: 'overdue' });
        expect(view.state.startDate).toEqual({ type: 'started' });
        expect(view.state.layout).toBe('board');
        expect(view.state.groupBy).toBe('assignee');
        expect(view.state.sort).toEqual([{ id: 'created_at', reversed: true }]);
      } finally {
        unmount();
        router.dispose();
        dispose();
      }
    }
  );
});

describe('a task another split already shows', () => {
  it('hands that split the keyboard for a click or Enter, and keeps it here for a step', async () => {
    const { router, dispose } = createRoot((dispose) => ({
      router: createSplitRouter({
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
      }),
      dispose,
    }));
    let view!: TasksViewContext;
    const Capture = () => {
      view = useTasksView();
      return null;
    };
    let unmount = () => {};
    try {
      await router.ready;
      const pane = router.panes()[0]!;
      ({ unmount } = render(() => (
        <SplitRouterProvider router={router}>
          <PaneScope pane={pane}>
            <TasksViewProvider
              sourceFactory={() => ({
                items: () => [],
                isLoading: () => false,
                isFetching: () => false,
                isLoadingMore: () => false,
                error: () => undefined,
                refresh: async () => {},
                hasMore: () => false,
                loadMore: async () => {},
                loadMoreGroup: async () => {},
                sortsSearchResults: false,
              })}
            >
              <Capture />
            </TasksViewProvider>
          </PaneScope>
        </SplitRouterProvider>
      )));
      await router.settled();

      view.openTask({ id: 'clicked-task' });
      expect(guard.canSelect).toHaveBeenLastCalledWith(
        expect.objectContaining({ id: 'clicked-task' }),
        undefined,
        { focus: true }
      );

      view.openTask({ id: 'stepped-task' }, { keepActive: true });
      expect(guard.canSelect).toHaveBeenLastCalledWith(
        expect.objectContaining({ id: 'stepped-task' }),
        undefined,
        { keepActive: true }
      );
    } finally {
      unmount();
      router.dispose();
      dispose();
    }
  });
});

describe('a tree layout URL', () => {
  afterEach(() => {
    flags.taskTree = true;
  });

  it.each([
    ['on', 'tree'],
    ['off', 'list'],
  ] as const)(
    'with the tree flag %s draws the %s layout and keeps tree in the URL',
    async (flag, drawn) => {
      flags.taskTree = flag === 'on';
      const { router, dispose } = createRoot((dispose) => ({
        router: createSplitRouter({
          routes: {
            definitions: [{ ...tasksSplitRoute, children: [taskDetailRoute] }],
            defaultRoute: () => ({
              matches: [{ id: tasksSplitRoute.id, params: {} }],
            }),
          },
          history: createMemoryHistory('/tasks?s0.tasks.layout=tree'),
          paneStore: createMemoryPaneStore(),
          policy: {
            placeNewPane: () => ({ insertAt: 0 }),
            closeAction: () => ({ type: 'keep' }),
            activate: () => {},
          },
        }),
        dispose,
      }));
      let view!: TasksViewContext;
      const Capture = () => {
        view = useTasksView();
        return null;
      };
      let unmount = () => {};
      try {
        await router.ready;
        const pane = router.panes()[0]!;
        const urlLayout = () =>
          tasksTabSearchCodec.parse(router.entry(pane)?.location.search?.tasks)
            .value.layout;
        ({ unmount } = render(() => (
          <SplitRouterProvider router={router}>
            <PaneScope pane={pane}>
              <TasksViewProvider
                sourceFactory={() => ({
                  items: () => [],
                  isLoading: () => false,
                  isFetching: () => false,
                  isLoadingMore: () => false,
                  error: () => undefined,
                  refresh: async () => {},
                  hasMore: () => false,
                  loadMore: async () => {},
                  loadMoreGroup: async () => {},
                  sortsSearchResults: false,
                })}
              >
                <Capture />
              </TasksViewProvider>
            </PaneScope>
          </SplitRouterProvider>
        )));
        await router.settled();
        expect(view.treeEnabled()).toBe(flag === 'on');
        expect(view.state.layout).toBe(drawn);
        expect(urlLayout()).toBe('tree');

        // Another control's URL write must not replace the stored layout.
        view.setState('groupBy', 'status');
        await router.settled();
        expect(view.state.layout).toBe(drawn);
        expect(urlLayout()).toBe('tree');
      } finally {
        unmount();
        router.dispose();
        dispose();
      }
    }
  );
});

describe('the column layout of a task list', () => {
  const record: SavedView = {
    id: '10000000-0000-4000-8000-000000000001',
    ownerId: 'viewer',
    name: 'Saved view',
    sharedTeamId: null,
    revision: 1,
    config: {
      kind: 'tasks',
      version: 1,
      columns: [{ id: 'assignees', width: 160 }],
      filters: {
        statusOptionIds: [],
        priorityOptionIds: [],
        assignees: [],
        creators: [],
        tags: [],
      },
    },
  };

  afterEach(() => {
    localStorage.clear();
    flags.taskColumns = true;
  });

  /** The Tasks view at `path`, with the saved view on offer. `reload` is a new page load. */
  async function openTasks(path: string) {
    const { router, dispose } = createRoot((dispose) => ({
      router: createSplitRouter({
        routes: {
          definitions: [{ ...tasksSplitRoute, children: [taskDetailRoute] }],
          defaultRoute: () => ({
            matches: [{ id: tasksSplitRoute.id, params: {} }],
          }),
        },
        history: createMemoryHistory(path),
        paneStore: createMemoryPaneStore(),
        policy: {
          placeNewPane: () => ({ insertAt: 0 }),
          closeAction: () => ({ type: 'keep' }),
          activate: () => {},
        },
      }),
      dispose,
    }));
    await router.ready;
    const pane = router.panes()[0]!;
    let view!: TasksViewContext;
    const Capture = () => {
      view = useTasksView();
      return null;
    };
    let unmount = () => {};
    const reload = async () => {
      unmount();
      ({ unmount } = render(() => (
        <SplitRouterProvider router={router}>
          <PaneScope pane={pane}>
            <TasksViewProvider
              savedViewsSource={() => ({
                items: () => [record],
                error: () => undefined,
                loading: () => false,
                hasMore: () => false,
                loadingMore: () => false,
                loadMore: async () => {},
                refresh: async () => {},
              })}
              savedViewSource={(selectedId) => ({
                data: () => (selectedId() === record.id ? record : undefined),
                viewerId: () => 'viewer',
                loading: () => false,
                error: () => undefined,
                refresh: async () => {},
              })}
              sourceFactory={() => ({
                items: () => [],
                isLoading: () => false,
                isFetching: () => false,
                isLoadingMore: () => false,
                error: () => undefined,
                refresh: async () => {},
                hasMore: () => false,
                loadMore: async () => {},
                loadMoreGroup: async () => {},
                sortsSearchResults: false,
              })}
            >
              <Capture />
            </TasksViewProvider>
          </PaneScope>
        </SplitRouterProvider>
      )));
      await router.settled();
    };
    await reload();
    return {
      view: () => view,
      shown: () =>
        view.columns
          .shown()
          .map((column) => [column.spec.id, column.width] as const),
      settled: () => router.settled(),
      reload,
      close: () => {
        unmount();
        router.dispose();
        dispose();
      },
    };
  }

  it('is the saved view’s own while one is open, and the device’s on every other list', async () => {
    const tasks = await openTasks('/tasks');
    try {
      const view = tasks.view();
      expect(view.columns.modified()).toBe(false);

      view.columns.toggle('createdBy');
      view.columns.setWidth('dueDate', 200);
      const deviceLayout = tasks.shown();
      expect(deviceLayout.map(([id]) => id)).not.toContain('createdBy');
      expect(deviceLayout).toContainEqual(['dueDate', 200]);

      view.selectSavedView(record.id);
      await tasks.settled();
      expect(tasks.shown()).toEqual([['assignees', 160]]);
      expect(view.savedViews?.view()).toMatchObject({
        kind: 'saved',
        dirty: false,
      });

      view.columns.toggle('dueDate');
      expect(tasks.shown().map(([id]) => id)).toEqual(['assignees', 'dueDate']);
      expect(view.savedViews?.view()).toMatchObject({
        kind: 'saved',
        dirty: true,
      });
      expect(view.savedViews?.capture()._unsafeUnwrap().columns).toEqual([
        { id: 'assignees', width: 160 },
        { id: 'dueDate' },
      ]);

      // A reload on the saved view keeps drawing the view's layout.
      await tasks.reload();
      const reloaded = tasks.view();
      expect(reloaded.state.savedViewActive).toBe(true);
      expect(tasks.shown()).toEqual([['assignees', 160]]);

      reloaded.leaveSavedView();
      await tasks.settled();
      expect(reloaded.state.savedViewActive).toBe(false);
      expect(tasks.shown()).toEqual(deviceLayout);

      // A new view starts from the device's layout and then keeps its own.
      reloaded.startSavedView();
      await tasks.settled();
      expect(reloaded.savedViews?.view()).toEqual({
        kind: 'new',
        changed: false,
      });
      expect(tasks.shown()).toEqual(deviceLayout);
      reloaded.columns.toggle('initiative');
      expect(tasks.shown()).not.toEqual(deviceLayout);
      expect(reloaded.savedViews?.view()).toEqual({
        kind: 'new',
        changed: true,
      });

      reloaded.leaveSavedView();
      await tasks.settled();
      expect(tasks.shown()).toEqual(deviceLayout);
    } finally {
      tasks.close();
    }
  });

  it('draws the default columns with the flag off, and keeps a saved view’s layout stored', async () => {
    flags.taskColumns = false;
    localStorage.setItem(
      'macro:tasks:columns:v1:viewer',
      '[{"id":"dueDate","width":200}]'
    );
    const tasks = await openTasks(`/tasks?s0.tasks.savedView=${record.id}`);
    try {
      const view = tasks.view();
      const defaultColumns = [
        'dueDate',
        'initiative',
        'assignees',
        'tags',
        'timestamp',
        'createdBy',
      ];
      expect(view.columns.modified()).toBe(false);
      expect(tasks.shown().map(([id]) => id)).toEqual(defaultColumns);
      // The view is not dirty, and a save would keep its layout.
      expect(view.savedViews?.view()).toMatchObject({
        kind: 'saved',
        dirty: false,
      });
      expect(view.savedViews?.capture()._unsafeUnwrap().columns).toEqual([
        { id: 'assignees', width: 160 },
      ]);

      view.leaveSavedView();
      await tasks.settled();
      expect(view.columns.modified()).toBe(false);
      expect(tasks.shown().map(([id]) => id)).toEqual(defaultColumns);
    } finally {
      tasks.close();
    }
  });
});
