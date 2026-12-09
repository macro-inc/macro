import 'fake-indexeddb/auto';
import type { createTaskWithProperties } from '@app/features/block-md/util/taskComposerProperties';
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
import { visibleTreeRows } from '@app/util/tree';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import { ItemDndProvider } from '@components/app/ItemDragAndDrop';
import {
  SplitLayoutContext,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type {
  SplitContent,
  SplitHandle,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import type { BlockOrchestrator } from '@core/orchestrator';
import type { TaskEntityWithProperties } from '@entity/types/entity';
import type { NotificationSource } from '@notifications';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { TagSetsProvider } from '@property/tags/tag-sets-context';
import { queryClient } from '@queries/client';
import { MutationUndoProvider } from '@queries/undo';
import type {
  ItemPreviewsQuery,
  SetEntityPropertyMutation,
} from '@service-storage/graphql/generated/graphql';
import { fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createMemo, createRoot } from 'solid-js';
import { afterAll, afterEach, expect, it, vi } from 'vitest';
import { buildTaskTree } from '../../core/task-tree';
import type {
  TasksDataSource,
  TasksDataSourceItem,
  UseTasksDataSourceOptions,
} from '../../queries/use-tasks-query';
import { TasksContent } from '../../tasks-content';
import {
  type TasksViewContext,
  TasksViewProvider,
  type TasksViewProviderProps,
  useTasksView,
} from '../../tasks-view-context';
import { boardEntity, boardProperty } from '../../tests/task-board-fixture';
import type { TaskCreateOptions, TasksViewState } from '../../types';

// The flag reads its override when its module loads.
vi.hoisted(() => vi.stubEnv('VITE_ENABLE_TASK_TREE', 'true'));

// jsdom lays nothing out, so the virtual list would draw one row. Report a
// row's height for each element it measures and give elements a layout
// parent; it then draws the rows that fit about 280px.
vi.stubGlobal(
  'ResizeObserver',
  class {
    constructor(private readonly report: ResizeObserverCallback) {}
    observe(target: Element) {
      queueMicrotask(() =>
        this.report(
          [
            { target, contentRect: new DOMRect(0, 0, 1000, 44) },
          ] as ResizeObserverEntry[],
          this
        )
      );
    }
    unobserve() {}
    disconnect() {}
  }
);
Object.defineProperty(HTMLElement.prototype, 'offsetParent', {
  get(this: HTMLElement) {
    return this.parentElement;
  },
});

// Nor can jsdom say which element is at a point. A drag is over the row the
// test names.
let rowUnderPointer: Element | null = null;
Object.defineProperty(document, 'elementFromPoint', {
  value: () => rowUnderPointer,
});

/** What the composer calls to save its task. */
type CreateTask = typeof createTaskWithProperties;

const GROUP = PROPERTY_OPTION_IDS.STATUS.NOT_STARTED;
const GROUP_ROW = `group:${GROUP}`;
const COLLAPSED_GROUP = PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS;
/** A row's ID is not its task's ID, as in the real data source. */
const rowOf = (taskId: string) => `row:${taskId}`;
const OUTSIDE_PARENT = '01a0cf92-3101-7e21-9a20-6e21058d20e0';

/** The service's answer to a name lookup: each task named after its ID. */
function previewsOf(ids: string[]): ItemPreviewsQuery {
  return {
    user: {
      id: 'viewer',
      soup: {
        items: ids.map((id) => ({
          __typename: 'GraphqlSoupDocument',
          appearance: null,
          id,
          displayName: `Name of ${id}`,
          documentName: `Name of ${id}`,
          fileType: 'md',
          subType: { __typename: 'GraphqlTaskSubType', isCompleted: false },
          properties: [],
          taskDependencies: null,
          viewerPermission: {
            __typename: 'GraphqlAccessLevelPermission',
            accessLevel: 'EDIT',
          },
        })),
      },
    },
  };
}

/** The service's answer to a saved Parent task: the property as stored. */
function savedParentTask(parentId: string): SetEntityPropertyMutation {
  return {
    setEntityProperty: {
      id: `assignment:${SYSTEM_PROPERTY_IDS.PARENT_TASK}`,
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.PARENT_TASK,
      displayName: 'Parent Task',
      dataType: 'ENTITY',
      isMultiSelect: false,
      specificEntityType: 'TASK',
      isSystem: true,
      isMetadata: false,
      value: {
        __typename: 'GraphqlEntityReferencePropertyValue',
        references: [
          { entityId: parentId, entityType: 'TASK', specificMessageId: null },
        ],
      },
    },
  };
}

// Only the network is replaced. A name lookup gets the names of both parents
// a test can ask for, the service refuses to create a task, and it stores
// the Parent task it is sent; every other request gets an empty answer.
let nameLookups: string[] = [];
let createTaskRequests: unknown[] = [];
let parentTaskSaves: { taskId: string; parentId: string }[] = [];
vi.stubGlobal('fetch', async (input: RequestInfo | URL, init?: RequestInit) => {
  const request = String(init?.body ?? '{}');
  if (String(input).endsWith('/documents/create_task')) {
    createTaskRequests.push(JSON.parse(request));
    return new Response(null, { status: 500 });
  }
  const { operationName, variables } = JSON.parse(request);
  if (operationName === 'SetEntityProperty') {
    const parentId = variables.input.value.entityReference.entityId;
    parentTaskSaves.push({ taskId: variables.input.entityId, parentId });
    return Response.json({ data: savedParentTask(parentId) });
  }
  if (operationName !== 'ItemPreviews') return Response.json({});
  nameLookups.push(request);
  return Response.json({ data: previewsOf(['parent', OUTSIDE_PARENT]) });
});

function task(id: string, parentId?: string): TaskEntityWithProperties {
  if (!parentId) return boardEntity(id);
  return boardEntity(id, [
    boardProperty(SYSTEM_PROPERTY_IDS.PARENT_TASK, {
      type: 'EntityReference',
      value: [{ entity_id: parentId, entity_type: 'TASK' }],
    }),
  ]);
}

/**
 * The rows the tasks data source gives the list for one group of `tasks`:
 * tree order, tree positions and collapsed rows hidden in the tree layout,
 * input order in the others. Only loading from the service is left out.
 */
function groupSource(
  tasks: TaskEntityWithProperties[],
  options: UseTasksDataSourceOptions,
  /** Loaded tasks of a second group, which is collapsed. */
  collapsedGroupTasks: TaskEntityWithProperties[] = []
): TasksDataSource {
  const entries = createMemo(() =>
    options.tree?.() ? buildTaskTree(tasks) : undefined
  );
  const header: TasksDataSourceItem = {
    kind: 'group-header',
    id: GROUP_ROW,
    groupId: GROUP,
    label: 'Not started',
    count: tasks.length,
  };
  const row = (
    entity: TaskEntityWithProperties,
    groupId: string = GROUP
  ): TasksDataSourceItem => ({
    kind: 'entity',
    id: rowOf(entity.id),
    entity,
    groupId,
  });
  const collapsedHeader: TasksDataSourceItem = {
    kind: 'group-header',
    id: `group:${COLLAPSED_GROUP}`,
    groupId: COLLAPSED_GROUP,
    label: 'In progress',
    count: collapsedGroupTasks.length,
  };
  const collapsedGroup =
    collapsedGroupTasks.length > 0 ? [collapsedHeader] : [];
  // A memo, as in the real source: a row keeps its identity, and so its
  // mounted row and open menu, until the rows change.
  const items = createMemo(() => {
    if (!options.isGroupExpanded(GROUP)) return [header, ...collapsedGroup];
    const tree = entries();
    const shown = tree
      ? visibleTreeRows(tree, options.isTaskCollapsed ?? (() => false)).map(
          (entry) => entry.task
        )
      : tasks;
    return [header, ...shown.map((task) => row(task)), ...collapsedGroup];
  });
  return {
    items,
    // Every loaded row, whatever is collapsed.
    boardRows: () => [
      header,
      ...tasks.map((task) => row(task)),
      ...collapsedGroup,
      ...collapsedGroupTasks.map((task) => row(task, COLLAPSED_GROUP)),
    ],
    treeMeta: (rowId) =>
      entries()?.find((entry) => rowOf(entry.task.id) === rowId),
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

// jsdom cannot scroll; a closing menu puts the page's scroll back.
const scrollTo = vi.spyOn(window, 'scrollTo').mockImplementation(() => {});

afterAll(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
  scrollTo.mockRestore();
});

let unmount = () => {};
afterEach(() => {
  unmount();
  unmount = () => {};
  nameLookups = [];
  createTaskRequests = [];
  parentTaskSaves = [];
  rowUnderPointer = null;
  setActiveScope('global');
});

/** The real task list over `tasks`, in a pane that owns the keyboard. */
async function mountTaskList(
  tasks: TaskEntityWithProperties[],
  layout: TasksViewState['layout'],
  /** What a page that embeds the list, such as a project, passes the view. */
  host: Pick<TasksViewProviderProps, 'scopeKey' | 'onCreateTask'> = {},
  collapsedGroupTasks: TaskEntityWithProperties[] = []
) {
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
  await router.ready;
  const pane = router.panes()[0]!;
  let grid!: HTMLDivElement;
  let tasksView!: TasksViewContext;
  // The list, its row menu and the composer use only these parts of the
  // split manager. It keeps the content of each component popover a test
  // opens, such as the task composer.
  const popovers: Extract<SplitContent, { type: 'component' }>[] = [];
  const manager: Partial<SplitManager> = {
    registerOpenViews: () => () => {},
    findOpenView: () => undefined,
    returnFocus: () => {},
    splits: () => [],
    getSplitByContent: () => undefined,
    canAppendSplit: () => false,
    createPopoverSplit: ({ content }) => {
      if (content.type === 'component') popovers.push(content);
      return undefined;
    },
  };
  setGlobalSplitManager(manager as SplitManager);

  function Capture() {
    tasksView = useTasksView();
    return null;
  }
  function Harness() {
    useHotKeyRoot();
    const [attachSplit, scopeId] = useHotkeyDOMScope('tasks-split');
    // The list and its view read only these parts of their split.
    const handle: Partial<SplitHandle> = {
      content: () => ({ type: 'component', id: 'tasks' }),
      currentEntryState: () => undefined,
      registerEntryStateCaptor: () => () => {},
    };
    const panel: Partial<SplitPanelContextType> = {
      handle: handle as SplitHandle,
      splitHotkeyScope: scopeId,
      isPanelActive: () => true,
      replaceOwnedSlot: (_name, factory) => factory(),
      // The selection toolbar finds its place in the page without it.
      panelRef: () => null,
    };
    // The notification feed has not started, so a row has nothing unread
    // and nothing muted.
    const notifications: Partial<NotificationSource> = {
      notificationsByEntity: () => ({}),
      mutedEntities: () => [],
      _notificationsQuery: {
        isStarted: false,
      } as NotificationSource['_notificationsQuery'],
    };
    return (
      <div ref={(element) => attachGlobalDOMScope(element)}>
        <div ref={attachSplit} tabIndex={-1}>
          <QueryClientProvider client={queryClient}>
            <AnalyticsContextProvider>
              <PosthogProvider>
                <UserContextProvider>
                  <GlobalAppStateProvider
                    notificationSource={notifications as NotificationSource}
                    blockOrchestrator={{} as BlockOrchestrator}
                  >
                    <SplitRouterProvider router={router}>
                      <PaneScope pane={pane}>
                        <SplitLayoutContext.Provider
                          value={{ manager: manager as SplitManager }}
                        >
                          <SplitPanelContext.Provider
                            value={panel as SplitPanelContextType}
                          >
                            <MutationUndoProvider>
                              <TagSetsProvider tagSets={() => []}>
                                <TasksViewProvider
                                  {...host}
                                  initialState={{ layout, groupBy: 'status' }}
                                  sourceFactory={(_state, options) =>
                                    groupSource(
                                      tasks,
                                      options,
                                      collapsedGroupTasks
                                    )
                                  }
                                >
                                  <Capture />
                                  <ItemDndProvider>
                                    <TasksContent
                                      ref={(element) => {
                                        grid = element;
                                      }}
                                    />
                                  </ItemDndProvider>
                                </TasksViewProvider>
                              </TagSetsProvider>
                            </MutationUndoProvider>
                          </SplitPanelContext.Provider>
                        </SplitLayoutContext.Provider>
                      </PaneScope>
                    </SplitRouterProvider>
                  </GlobalAppStateProvider>
                </UserContextProvider>
              </PosthogProvider>
            </AnalyticsContextProvider>
          </QueryClientProvider>
        </div>
      </div>
    );
  }
  const view = render(() => <Harness />);
  unmount = () => {
    view.unmount();
    router.dispose();
    dispose();
    setGlobalSplitManager(undefined);
  };
  await router.settled();
  grid.focus();
  // The virtual list draws the rest of the rows once it has their sizes.
  await Promise.resolve();

  const rows = () => view.getAllByRole('row').filter((row) => row.id);
  return {
    view,
    rowIds: () => rows().map((row) => row.id),
    levels: () => rows().map((row) => row.getAttribute('aria-level')),
    caret: (taskId: string) =>
      view.queryByRole('button', { name: `Subtasks of ${taskId}` }),
    focusedRow: () => grid.getAttribute('aria-activedescendant'),
    openTask: () => tasksView.selectedTask()?.id,
    /** Moves the pointer over a task's row, which gives it the list focus. */
    hover: (taskId: string) =>
      fireEvent.mouseMove(view.getByText(taskId, { selector: 'span' })),
    // Each waits for the route and for the virtual list to draw new rows.
    click: async (element: HTMLElement) => {
      fireEvent.click(element);
      await router.settled();
    },
    press: async (key: string) => {
      fireEvent.keyDown(grid, { key });
      fireEvent.keyUp(grid, { key });
      await router.settled();
    },
    /** Adds a task's row to the selection, as Ctrl or Command and a click. */
    select: (taskId: string) =>
      fireEvent.click(view.getByText(taskId, { selector: 'span' }), {
        metaKey: true,
      }),
    selectedRowIds: () =>
      rows()
        .filter((row) => row.getAttribute('aria-selected') === 'true')
        .map((row) => row.id),
    /** Right-clicks a task's row and waits for its menu. */
    openRowMenu: async (taskId: string) => {
      fireEvent.contextMenu(view.getByText(taskId, { selector: 'span' }));
      await screen.findByRole('menu');
    },
    menuItem: (name: string) => screen.queryByRole('menuitem', { name }),
    menuEndsWithDivider: () => {
      const lastItem = screen.getAllByRole('menuitem').at(-1)!;
      return screen
        .queryAllByRole('separator')
        .some(
          (divider) =>
            lastItem.compareDocumentPosition(divider) &
            Node.DOCUMENT_POSITION_FOLLOWING
        );
    },
    /** Picks a menu item with the mouse and waits for the menu to close. */
    pick: async (item: HTMLElement) => {
      // The menu acts when the main button comes up over an item. jsdom has
      // no PointerEvent, and a mouse event carries the button it needs.
      fireEvent(
        item,
        new MouseEvent('pointerup', { bubbles: true, button: 0 })
      );
      await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
    },
    popovers: () => popovers,
    /**
     * Drags a task's row onto another task's row with the mouse and lets go
     * there, as the app's drag sensor sees it.
     */
    drag: async (
      taskId: string,
      ontoTaskId: string,
      held: { altKey?: true } = {}
    ) => {
      const rowOfTask = (id: string) =>
        view.getByText(id, { selector: 'span' }).closest('[role="row"]');
      if (held.altKey) fireEvent.keyDown(window, { key: 'Alt', altKey: true });
      fireEvent.mouseDown(rowOfTask(taskId)!, { button: 0 });
      rowUnderPointer = rowOfTask(ontoTaskId);
      // The drag starts once the pointer is 10px from where it went down.
      fireEvent.mouseMove(window, { buttons: 1, clientX: 50, clientY: 50 });
      fireEvent.mouseUp(window, { button: 0, clientX: 50, clientY: 50 });
      if (held.altKey) fireEvent.keyUp(window, { key: 'Alt' });
      await router.settled();
    },
    /** Changes the layout, as the layout switcher does. */
    showLayout: async (next: TasksViewState['layout']) => {
      tasksView.setState('layout', next);
      await router.settled();
      await Promise.resolve();
    },
  };
}

const FAMILY = [
  task('parent'),
  task('child', 'parent'),
  task('grandchild', 'child'),
  task('other'),
];
const FAMILY_ROWS = [
  GROUP_ROW,
  ...['parent', 'child', 'grandchild', 'other'].map(rowOf),
];
const PARENT_COLLAPSED_ROWS = [GROUP_ROW, rowOf('parent'), rowOf('other')];

it('nests subtasks one level deeper, with a caret only on a task that has subtasks', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  expect(list.levels()).toEqual([null, '1', '2', '3', '1']);
  expect(list.caret('parent')?.getAttribute('aria-expanded')).toBe('true');
  expect(list.caret('child')).not.toBeNull();
  expect(list.caret('grandchild')).toBeNull();
  expect(list.caret('other')).toBeNull();
});

it('hides and shows the subtasks on a caret click, without opening the task', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  await list.click(list.caret('parent')!);
  expect(list.rowIds()).toEqual(PARENT_COLLAPSED_ROWS);
  expect(list.caret('parent')?.getAttribute('aria-expanded')).toBe('false');
  expect(list.focusedRow()).toBe(rowOf('parent'));
  expect(list.openTask()).toBeUndefined();

  await list.click(list.caret('parent')!);
  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  expect(list.caret('parent')?.getAttribute('aria-expanded')).toBe('true');
  expect(list.openTask()).toBeUndefined();

  // Focus on a row that the collapse hides moves to the collapsed task.
  list.hover('grandchild');
  expect(list.focusedRow()).toBe(rowOf('grandchild'));
  await list.click(list.caret('child')!);
  expect(list.focusedRow()).toBe(rowOf('child'));

  // The same click beside the caret opens the task.
  await list.click(list.view.getByText('parent'));
  expect(list.openTask()).toBe('parent');
});

it('expands the focused parent on Right and L, and collapses it on Left with focus kept', async () => {
  const list = await mountTaskList(FAMILY, 'tree');
  expect(list.focusedRow()).toBe(rowOf('parent'));

  await list.press('ArrowLeft');
  expect(list.rowIds()).toEqual(PARENT_COLLAPSED_ROWS);
  expect(list.focusedRow()).toBe(rowOf('parent'));

  await list.press('ArrowRight');
  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  expect(list.focusedRow()).toBe(rowOf('parent'));

  await list.press('ArrowLeft');
  await list.press('l');
  expect(list.rowIds()).toEqual(FAMILY_ROWS);
});

it('collapses the group on Left from a task without subtasks', async () => {
  const list = await mountTaskList(FAMILY, 'tree');
  list.hover('other');
  expect(list.focusedRow()).toBe(rowOf('other'));

  await list.press('ArrowLeft');
  expect(list.rowIds()).toEqual([GROUP_ROW]);
  expect(list.focusedRow()).toBe(GROUP_ROW);
});

it('collapses the group on Left from a parent that is already collapsed', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  await list.press('ArrowLeft');
  expect(list.caret('parent')?.getAttribute('aria-expanded')).toBe('false');
  await list.press('ArrowLeft');
  expect(list.rowIds()).toEqual([GROUP_ROW]);
  expect(list.focusedRow()).toBe(GROUP_ROW);
});

it('names the parent only on a subtask whose parent is not a row of the list', async () => {
  const list = await mountTaskList(
    [task('parent'), task('child', 'parent'), task('orphan', OUTSIDE_PARENT)],
    'tree'
  );

  expect(await list.view.findByText(`Name of ${OUTSIDE_PARENT}`)).toBeDefined();
  expect(list.view.queryByText('Name of parent')).toBeNull();
  // The subtask under its parent never asked for the parent's name.
  expect(nameLookups.join()).toContain(OUTSIDE_PARENT);
  expect(nameLookups.join()).not.toContain('"parent"');
});

it('draws the rows as before in the list layout: no caret and no level', async () => {
  const list = await mountTaskList(FAMILY, 'list');

  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  expect(list.levels()).toEqual([null, null, null, null, null]);
  expect(list.caret('parent')).toBeNull();

  // Left keeps collapsing the group.
  await list.press('ArrowLeft');
  expect(list.rowIds()).toEqual([GROUP_ROW]);
});

it("opens the composer for a subtask of the right-clicked task, and shows that task's subtasks", async () => {
  const list = await mountTaskList(FAMILY, 'tree');
  await list.click(list.caret('child')!);
  expect(list.rowIds()).not.toContain(rowOf('grandchild'));
  // Other menu items act on the whole selection; this one on its row alone.
  list.select('parent');
  list.select('child');
  expect(list.selectedRowIds()).toEqual([rowOf('parent'), rowOf('child')]);

  await list.openRowMenu('child');
  await list.pick(list.menuItem('Add subtask')!);

  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  expect(list.popovers()).toMatchObject([
    { type: 'component', id: 'task-compose' },
  ]);
  // Saving the composer asks the service for a task under the row's task.
  const save = list.popovers()[0]?.params?.createTask as CreateTask;
  await save('Step', '', [], new Map(), () => {}, { showFailureToast: false });
  expect(createTaskRequests).toEqual([
    expect.objectContaining({
      taskName: 'Step',
      propertyValues: expect.arrayContaining([
        {
          propertyId: SYSTEM_PROPERTY_IDS.PARENT_TASK,
          value: {
            type: 'entity_reference',
            reference: { entity_id: 'child', entity_type: 'TASK' },
          },
        },
      ]),
    }),
  ]);
});

it("hands a subtask to the host's own task creation, with the right-clicked task as its parent", async () => {
  const hostCreations: TaskCreateOptions[] = [];
  const list = await mountTaskList(FAMILY, 'tree', {
    scopeKey: 'initiative:project:tasks',
    onCreateTask: (options) => hostCreations.push(options ?? {}),
  });

  await list.click(list.caret('child')!);
  expect(list.rowIds()).not.toContain(rowOf('grandchild'));

  await list.openRowMenu('child');
  await list.pick(list.menuItem('Add subtask')!);

  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  // The host opens its composer, which keeps the task in the host's scope.
  expect(list.popovers()).toEqual([]);
  expect(hostCreations).toHaveLength(1);
  expect(
    hostCreations[0]?.composerContext?.initialPropertyValues?.[
      SYSTEM_PROPERTY_IDS.PARENT_TASK
    ]
  ).toEqual({
    valueType: 'ENTITY',
    refs: [{ entity_id: 'child', entity_type: 'TASK' }],
  });
});

it('offers no Add subtask in a host that creates no tasks', async () => {
  const list = await mountTaskList(FAMILY, 'tree', {
    scopeKey: 'initiative:project:tasks',
  });

  await list.openRowMenu('child');
  expect(list.menuItem('Add subtask')).toBeNull();
  expect(list.menuEndsWithDivider()).toBe(false);
});

it('offers no Add subtask in the list layout', async () => {
  const list = await mountTaskList(FAMILY, 'list');

  await list.openRowMenu('child');
  expect(list.menuItem('Add subtask')).toBeNull();
  // Nor a divider with nothing under it, where the item would be.
  expect(list.menuEndsWithDivider()).toBe(false);
});

it("makes a task dropped on a task's row its subtask, and shows that task's subtasks", async () => {
  const list = await mountTaskList(FAMILY, 'tree');
  await list.click(list.caret('child')!);
  expect(list.rowIds()).not.toContain(rowOf('grandchild'));

  await list.drag('other', 'child');

  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  await waitFor(() =>
    expect(parentTaskSaves).toEqual([{ taskId: 'other', parentId: 'child' }])
  );
});

it('moves the whole selection when one of its rows is dropped, then clears the selection', async () => {
  const list = await mountTaskList([...FAMILY, task('loose')], 'tree');
  list.select('other');
  list.select('loose');

  await list.drag('loose', 'parent');

  await waitFor(() =>
    expect(parentTaskSaves).toEqual([
      { taskId: 'other', parentId: 'parent' },
      { taskId: 'loose', parentId: 'parent' },
    ])
  );
  await waitFor(() => expect(list.selectedRowIds()).toEqual([]));
});

it('moves nothing when a task is dropped on its own subtask', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  await list.drag('parent', 'grandchild');
  // A later drop that does move a task: its save is the only one.
  await list.drag('other', 'parent');

  await waitFor(() => expect(parentTaskSaves).not.toEqual([]));
  expect(parentTaskSaves).toEqual([{ taskId: 'other', parentId: 'parent' }]);
});

it('moves nothing when a task is dropped on a subtask of its subtask in a collapsed group', async () => {
  // 'middle' links the two rows, and its group hides it.
  const list = await mountTaskList(
    [task('top'), task('leaf', 'middle'), task('other')],
    'tree',
    {},
    [task('middle', 'top')]
  );

  await list.drag('top', 'leaf');
  await list.drag('other', 'top');

  await waitFor(() => expect(parentTaskSaves).not.toEqual([]));
  expect(parentTaskSaves).toEqual([{ taskId: 'other', parentId: 'top' }]);
});

it('moves nothing when the drag is a copy, with Alt held', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  await list.drag('other', 'child', { altKey: true });
  await list.drag('other', 'parent');

  await waitFor(() => expect(parentTaskSaves).not.toEqual([]));
  expect(parentTaskSaves).toEqual([{ taskId: 'other', parentId: 'parent' }]);
});

it('takes no dropped task in the list layout, and takes one after a switch to the tree', async () => {
  const list = await mountTaskList(FAMILY, 'list');

  await list.drag('other', 'child');
  await list.showLayout('tree');
  await list.drag('other', 'parent');

  await waitFor(() => expect(parentTaskSaves).not.toEqual([]));
  expect(parentTaskSaves).toEqual([{ taskId: 'other', parentId: 'parent' }]);
});
