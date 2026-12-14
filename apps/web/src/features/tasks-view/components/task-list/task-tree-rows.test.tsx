import 'fake-indexeddb/auto';
import type { ColumnLayout } from '@app/components/list/columns/column-layout';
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
import {
  enableTaskColumns,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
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
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { TagSetsProvider } from '@property/tags/tag-sets-context';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { MutationUndoProvider } from '@queries/undo';
import type {
  ItemPreviewsQuery,
  PropertyCatalogDefinitionsWithOptionsQuery,
  SetEntityPropertyMutation,
} from '@service-storage/graphql/generated/graphql';
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createEffect, createRoot, on } from 'solid-js';
import { afterAll, afterEach, expect, it, onTestFinished, vi } from 'vitest';
import {
  isTaskListColumn,
  taskPropertyColumnId,
} from '../../core/task-columns';
import {
  TASK_TREE_DEPTH_ALL,
  TASK_TREE_DEPTH_DEFAULT,
} from '../../core/task-tree-expansion';
import { TasksContent } from '../../tasks-content';
import {
  type TasksViewContext,
  TasksViewProvider,
  type TasksViewProviderProps,
  useTasksView,
} from '../../tasks-view-context';
import { boardEntity } from '../../tests/task-board-fixture';
import {
  GROUP_ROW,
  groupSource,
  rowOf,
  task,
} from '../../tests/task-tree-source';
import type { TaskCreateOptions, TasksViewState } from '../../types';
import { taskListGridTemplate } from './task-grid-template';

// Exercise the same flag source as a local stack.
vi.hoisted(() => {
  vi.stubEnv('VITE_FEATURE_FLAGS_SOURCE', 'flagpig');
  vi.stubEnv('VITE_LOCAL_SERVERS', 'flagpig');
});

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
// jsdom has no intersections: a list with a layout watches for a sideways
// scroll, which never happens here.
vi.stubGlobal(
  'IntersectionObserver',
  class {
    observe() {}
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
// Every row's indent columns start 100px in and are 28px wide.
const COLUMNS = new DOMRect(100, 0, 28, 36);
const measure = HTMLElement.prototype.getBoundingClientRect;
vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(
  function (this: HTMLElement) {
    return this.hasAttribute('data-task-tree-column')
      ? COLUMNS
      : measure.call(this);
  }
);

/** What the composer calls to save its task. */
type CreateTask = typeof createTaskWithProperties;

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
function savedParentTask(parentId: string | null): SetEntityPropertyMutation {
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
      value:
        parentId === null
          ? null
          : {
              __typename: 'GraphqlEntityReferencePropertyValue',
              references: [
                {
                  entityId: parentId,
                  entityType: 'TASK',
                  specificMessageId: null,
                },
              ],
            },
    },
  };
}

const STAGE = '01a0cf92-3101-7e21-9a20-6e21058d20e1';
const STAGE_DESIGN = '01a0cf92-3101-7e21-9a20-6e21058d20e2';
const STAGE_COLUMN = taskPropertyColumnId(STAGE);

/** The service's property definitions: one custom select, Stage. */
const DEFINITIONS: PropertyCatalogDefinitionsWithOptionsQuery = {
  user: {
    id: 'viewer',
    propertyDefinitions: [
      {
        __typename: 'GraphqlPropertyDefinition',
        id: STAGE,
        displayName: 'Stage',
        dataType: 'SELECT_STRING',
        isMultiSelect: false,
        specificEntityType: null,
        isSystem: false,
        isMetadata: false,
        createdAt: '2026-01-01T00:00:00Z',
        updatedAt: '2026-01-01T00:00:00Z',
        owner: { scope: 'USER', principalId: 'viewer' },
        options: [
          {
            __typename: 'GraphqlPropertyOption',
            id: STAGE_DESIGN,
            propertyDefinitionId: STAGE,
            displayOrder: 0,
            color: null,
            group: null,
            owner: null,
            sourceOptionId: null,
            archived: false,
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
            value: {
              __typename: 'GraphqlStringPropertyOptionValue',
              stringValue: 'Design',
            },
          },
        ],
      },
    ],
  },
};

/**
 * A task whose Stage is Design, as a list row carries a custom property: the
 * option's id without its label, and the system as its owner.
 */
const STAGED = boardEntity('staged', [
  {
    id: `assignment:${STAGE}`,
    definition: {
      id: STAGE,
      display_name: 'Stage',
      data_type: 'SELECT_STRING',
      is_multi_select: false,
      specific_entity_type: null,
      is_metadata: false,
      is_system: false,
      owner: { scope: 'system' },
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
    },
    value: { type: 'SelectOption', value: [STAGE_DESIGN] },
  },
]);

// Only the network is replaced. A name lookup gets the names of both parents
// a test can ask for, the service refuses to create a task, it stores the
// Parent task it is sent, and it lists the property definitions; every other
// request gets an empty answer.
let nameLookups: string[] = [];
let createTaskRequests: unknown[] = [];
let parentTaskSaves: { taskId: string; parentId: string | null }[] = [];
let taskColumnsFlag = false;
vi.stubGlobal('fetch', async (input: RequestInfo | URL, init?: RequestInit) => {
  if (String(input).endsWith('/api/flags')) {
    return Response.json({
      flags: {
        'enable-task-tree': true,
        'enable-task-columns': taskColumnsFlag,
      },
    });
  }
  const request = String(init?.body ?? '{}');
  if (String(input).endsWith('/documents/create_task')) {
    createTaskRequests.push(JSON.parse(request));
    return new Response(null, { status: 500 });
  }
  const { operationName, variables } = JSON.parse(request);
  if (operationName === 'SetEntityProperty') {
    // A cleared Parent task is saved as no value. A task whose fixture
    // property holds a list of parents is saved as a list of one.
    const { entityReference, multiEntityReference } =
      variables.input.value ?? {};
    const parentId =
      (entityReference ?? multiEntityReference?.[0])?.entityId ?? null;
    parentTaskSaves.push({ taskId: variables.input.entityId, parentId });
    return Response.json({ data: savedParentTask(parentId) });
  }
  if (operationName === 'PropertyCatalogDefinitionsWithOptions') {
    return Response.json({ data: DEFINITIONS });
  }
  if (operationName !== 'ItemPreviews') return Response.json({});
  nameLookups.push(request);
  return Response.json({ data: previewsOf(['parent', OUTSIDE_PARENT]) });
});

// jsdom cannot scroll; a closing menu puts the page's scroll back.
const scrollTo = vi.spyOn(window, 'scrollTo').mockImplementation(() => {});

afterAll(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
  scrollTo.mockRestore();
});

/**
 * Flips the task columns flag in flagPig. The app asks flagPig again on a
 * window focus; a focus during an earlier ask joins that ask, so ask until
 * the answer is the new one.
 */
async function setTaskColumnsFlag(on: boolean) {
  taskColumnsFlag = on;
  await waitFor(() => {
    window.dispatchEvent(new Event('focus'));
    expect(isFeatureEnabled(enableTaskColumns)).toBe(on);
  });
}

let unmount = () => {};
afterEach(async () => {
  unmount();
  unmount = () => {};
  nameLookups = [];
  createTaskRequests = [];
  parentTaskSaves = [];
  rowUnderPointer = null;
  await setTaskColumnsFlag(false);
  queryClient.removeQueries({ queryKey: authKeys.userInfo.queryKey });
  setActiveScope('global');
});

/** The real task list over `tasks`, in a pane that owns the keyboard. */
async function mountTaskList(
  tasks: TaskEntityWithProperties[],
  layout: TasksViewState['layout'],
  /** What a page that embeds the list, such as a project, passes the view. */
  host: Pick<
    TasksViewProviderProps,
    'scopeKey' | 'onCreateTask' | 'hideTaskProject' | 'hideTaskAssignees'
  > = {},
  collapsedGroupTasks: TaskEntityWithProperties[] = [],
  /** How many tree levels show open; the tests read every level unless set. */
  treeDepth: number = TASK_TREE_DEPTH_ALL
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
      mutePreferences: () => new Map(),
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
                                  initialState={{
                                    layout,
                                    groupBy: 'status',
                                    treeDepth,
                                  }}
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
  // A row's element id is its key after the list's own prefix.
  const keyOf = (row: HTMLElement) => {
    const start = row.id.search(/(row|group):/);
    if (start < 0) throw new Error(`no row key in the element id ${row.id}`);
    return row.id.slice(start);
  };
  return {
    view,
    rowIds: () => rows().map(keyOf),
    levels: () => rows().map((row) => row.getAttribute('aria-level')),
    /**
     * What opens or closes a task's subtasks: the Stub mark under its row
     * while they are hidden, else the thread line that starts under it.
     */
    branch: (taskId: string) =>
      view.container.querySelector<HTMLElement>(
        `[data-task-tree-mark="${taskId}"]`
      ) ??
      view.container.querySelector<HTMLElement>(
        `[data-task-tree-line="${taskId}"]`
      ),
    /** Whether a task's subtasks show; null for a task without any. */
    expanded: (taskId: string) => {
      if (view.container.querySelector(`[data-task-tree-mark="${taskId}"]`))
        return false;
      return view.container.querySelector(`[data-task-tree-line="${taskId}"]`)
        ? true
        : null;
    },
    /** The row `aria-activedescendant` names, by key, when it is in this list. */
    focusedRow: () => {
      const row = document.getElementById(
        grid.getAttribute('aria-activedescendant') ?? ''
      );
      return row && grid.contains(row) ? keyOf(row) : undefined;
    },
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
        .map(keyOf),
    /** Right-clicks a task's row and waits for its menu. */
    openRowMenu: async (taskId: string) => {
      fireEvent.contextMenu(view.getByText(taskId, { selector: 'span' }));
      await screen.findByRole('menu');
    },
    menuItem: (name: string) => screen.queryByRole('menuitem', { name }),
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
    /** The column controller, as the Display menu and a header drag use it. */
    chosenColumns: tasksView.columns,
    /** Sets the stored column layout, as a restored one arrives. */
    storeColumns: (layout: ColumnLayout) =>
      tasksView.setState('columns', layout),
    storedColumns: () => tasksView.state.columns,
    sort: () => tasksView.state.sort.map((item) => ({ ...item })),
    /** Counts the times the stored column layout changes from now on. */
    countColumnWrites: () => {
      let writes = 0;
      const stop = createRoot((disposeCount) => {
        createEffect(
          on(
            () => tasksView.state.columns,
            () => {
              writes += 1;
            },
            { defer: true }
          )
        );
        return disposeCount;
      });
      return () => {
        stop();
        return writes;
      };
    },
    /**
     * Presses a column's resize handle with the mouse, moves the pointer
     * right one pixel at a time, and lets go.
     */
    dragResizeHandle: (columnLabel: string, pixels: number) => {
      const handle = view.getByRole('separator', {
        name: `Resize ${columnLabel}`,
      });
      // jsdom has no pointer capture and no PointerEvent: a mouse event with
      // the pointer's id stands in.
      handle.setPointerCapture = () => {};
      handle.hasPointerCapture = () => false;
      const pointer = (type: string, clientX: number) =>
        fireEvent(
          handle,
          Object.assign(
            new MouseEvent(type, { bubbles: true, button: 0, clientX }),
            { pointerId: 1 }
          )
        );
      pointer('pointerdown', 500);
      fireEvent.mouseDown(handle, { button: 0, clientX: 500 });
      for (let moved = 1; moved <= pixels; moved += 1)
        pointer('pointermove', 500 + moved);
      pointer('pointerup', 500 + pixels);
      fireEvent.mouseUp(handle, { button: 0, clientX: 500 + pixels });
      fireEvent.click(handle, { button: 0, clientX: 500 + pixels });
    },
    /**
     * Presses a column's header with the mouse, moves the pointer to `toX`
     * and lets go. Gives where the insertion line showed the column would
     * land. jsdom lays nothing out, so every header cell is 200px wide: the
     * title from 200px, then each shown column.
     */
    dragHeader: async (columnLabel: string, toX: number) => {
      const lefts: Record<string, number> = { content: 200 };
      tasksView.columns.shown().forEach(({ spec }, index) => {
        lefts[spec.id] = 400 + 200 * index;
      });
      const layout = vi
        .spyOn(HTMLElement.prototype, 'getBoundingClientRect')
        .mockImplementation(function (this: HTMLElement) {
          const left = lefts[this.dataset.column ?? ''];
          return left === undefined
            ? new DOMRect(0, 0, 1000, 400)
            : new DOMRect(left, 0, 200, 40);
        });
      const header = view.getByRole('columnheader', { name: columnLabel });
      const from = lefts[header.dataset.column ?? ''] + 100;
      fireEvent.mouseDown(header, { button: 0, clientX: from, clientY: 20 });
      fireEvent.mouseMove(document, { buttons: 1, clientX: toX, clientY: 20 });
      await Promise.resolve();
      const line = grid.querySelector<HTMLElement>('[data-drop-target]');
      const landing = line && {
        targetId: line.dataset.dropTarget,
        edge: line.dataset.dropEdge,
      };
      fireEvent.mouseUp(document, { button: 0, clientX: toX, clientY: 20 });
      layout.mockRestore();
      return landing;
    },
    /** The grid a header and a row would get for the columns the list drew. */
    gridTemplate: (table: boolean) =>
      taskListGridTemplate(
        tasksView.columns
          .shown()
          .flatMap(({ spec }) => (isTaskListColumn(spec) ? [spec] : [])),
        { table }
      ),
    row: (taskId: string) =>
      rows().find((row) => keyOf(row) === rowOf(taskId))!,
    /**
     * Records every DOM change in the list from now on. `stop` gives each
     * as where it happened: the list root, a column's resize handle in the
     * header, or the column of the cell it built, removed or changed inside;
     * `null` for any other place, such as a row.
     */
    watchChanges: () => {
      const records: MutationRecord[] = [];
      const observer = new MutationObserver((batch) => records.push(...batch));
      observer.observe(grid, {
        subtree: true,
        childList: true,
        attributes: true,
      });
      const cellOf = (node: Node) =>
        (node instanceof Element ? node : node.parentElement)
          ?.closest('[data-column]')
          ?.getAttribute('data-column') ?? null;
      const placeOf = (node: Node) => {
        if (node === grid) return 'list';
        const isHandle =
          node instanceof Element && node.getAttribute('role') === 'separator';
        return isHandle ? `${cellOf(node)} resize handle` : cellOf(node);
      };
      return {
        stop: () => {
          records.push(...observer.takeRecords());
          observer.disconnect();
          return {
            attributes: records
              .filter((record) => record.type === 'attributes')
              .map((record) => ({
                on: placeOf(record.target),
                name: record.attributeName,
              })),
            built: records.flatMap((record) =>
              [...record.addedNodes, ...record.removedNodes].map(
                (node) => cellOf(node) ?? cellOf(record.target)
              )
            ),
          };
        },
      };
    },
    /** The column each cell names, in the header and in a task's row. */
    columns: (taskId: string) => ({
      header: view.getAllByRole('columnheader').map(columnOf),
      row: Array.from(
        rows()
          .find((row) => keyOf(row) === rowOf(taskId))
          ?.querySelectorAll('[data-column]') ?? [],
        columnOf
      ),
    }),
    /**
     * Drags a task's row onto another task's row with the mouse and lets go
     * there, as the app's drag sensor sees it. The pointer is in the indent
     * column `column`; without one it is right of every column. With `hold`
     * the mouse button stays down.
     */
    drag: async (
      taskId: string,
      ontoTaskId: string,
      held: { altKey?: true; column?: number; hold?: true } = {}
    ) => {
      // By ID: a ghost of the task shows its name too.
      const rowOfTask = (id: string) =>
        view.container.querySelector(`[id$="-${rowOf(id)}"]`);
      const at = {
        clientX: COLUMNS.left + COLUMNS.width * (held.column ?? 20) + 1,
        clientY: 50,
      };
      if (held.altKey) fireEvent.keyDown(window, { key: 'Alt', altKey: true });
      fireEvent.mouseDown(rowOfTask(taskId)!, { button: 0 });
      rowUnderPointer = rowOfTask(ontoTaskId);
      // The drag starts once the pointer is 10px from where it went down.
      fireEvent.mouseMove(window, { buttons: 1, ...at });
      if (!held.hold) fireEvent.mouseUp(window, { button: 0, ...at });
      if (held.altKey) fireEvent.keyUp(window, { key: 'Alt' });
      await router.settled();
    },
    /** Top to bottom: each task row's ID, and each ghost as `ghost of <task>`. */
    rowsAndGhosts: () =>
      [
        ...view.container.querySelectorAll<HTMLElement>(
          '[role="row"][id*="-row:"], [data-task-drop-ghost]'
        ),
      ].map((row) =>
        row.id ? keyOf(row) : `ghost of ${row.dataset.taskDropGhost}`
      ),
    /** The drop line: whether the drop moves a task, and the rows it runs down. */
    dropLine: () => {
      const parts = [
        ...view.container.querySelectorAll<HTMLElement>(
          '[data-task-drop-line]'
        ),
      ];
      const rows = parts.map((part) => {
        const row = part.closest<HTMLElement>(
          '[role="row"], [data-task-drop-ghost]'
        );
        return row?.id ? keyOf(row) : `ghost of ${row?.dataset.taskDropGhost}`;
      });
      return (
        parts[0] && `${parts[0].dataset.taskDropLine} on ${rows.join(', ')}`
      );
    },
    /** Changes the layout, as the layout switcher does. */
    showLayout: async (next: TasksViewState['layout']) => {
      tasksView.setState('layout', next);
      await router.settled();
      await Promise.resolve();
    },
  };
}

const columnOf = (cell: Element) => cell.getAttribute('data-column');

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

it('nests subtasks one level deeper, with a thread line only from a task that has subtasks', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  // The first mount may land before flagPig's first answer.
  await vi.waitFor(() =>
    expect(list.levels()).toEqual([null, '1', '2', '3', '1'])
  );
  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  expect(list.expanded('parent')).toBe(true);
  expect(list.branch('child')).not.toBeNull();
  expect(list.branch('grandchild')).toBeNull();
  expect(list.branch('other')).toBeNull();
});

it('opens only the top level by default, and the Stub mark opens a deeper task', async () => {
  const list = await mountTaskList(
    FAMILY,
    'tree',
    {},
    [],
    TASK_TREE_DEPTH_DEFAULT
  );

  await vi.waitFor(() =>
    expect(list.rowIds()).toEqual([
      GROUP_ROW,
      ...['parent', 'child', 'other'].map(rowOf),
    ])
  );
  expect(list.expanded('parent')).toBe(true);
  expect(list.expanded('child')).toBe(false);

  await list.click(list.branch('child')!);
  expect(list.rowIds()).toEqual(FAMILY_ROWS);
});

it('hides the subtasks on a click on their thread line and shows them on the Stub mark, without opening the task', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  await list.click(list.branch('parent')!);
  expect(list.rowIds()).toEqual(PARENT_COLLAPSED_ROWS);
  expect(list.expanded('parent')).toBe(false);
  expect(list.focusedRow()).toBe(rowOf('parent'));
  expect(list.openTask()).toBeUndefined();

  await list.click(list.branch('parent')!);
  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  expect(list.expanded('parent')).toBe(true);
  expect(list.openTask()).toBeUndefined();

  // Focus on a row that the collapse hides moves to the collapsed task.
  list.hover('grandchild');
  expect(list.focusedRow()).toBe(rowOf('grandchild'));
  await list.click(list.branch('child')!);
  expect(list.focusedRow()).toBe(rowOf('child'));

  // A click on the name opens the task.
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
  expect(list.expanded('parent')).toBe(false);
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

it('moves the parent pill from the title to the Parent task column while it shows, and keeps each pill as other columns change', async () => {
  await setTaskColumnsFlag(true);
  signIn();
  const list = await mountTaskList(
    [task('parent'), task('child', 'parent'), task('orphan', OUTSIDE_PARENT)],
    'tree'
  );
  const parentPills = (taskId: string) =>
    // A pill is named for its property, then the task it points to.
    within(list.row(taskId)).queryAllByRole('button', {
      name: (name) => name.startsWith(`${SYSTEM_PROPERTY_IDS.PARENT_TASK}: `),
    });
  const placesOf = (taskId: string) =>
    parentPills(taskId).map((pill) =>
      pill.closest('[data-column]')?.getAttribute('data-column')
    );

  // The column is off by default: only a subtask whose parent is not a row
  // names it, in its title.
  await waitFor(() => expect(placesOf('orphan')).toEqual(['content']));
  expect(placesOf('child')).toEqual([]);

  list.storeColumns([{ id: 'parentTask' }, { id: 'dueDate' }]);
  // The column names every subtask's parent, and the title no longer does.
  await waitFor(() => expect(placesOf('orphan')).toEqual(['parentTask']));
  await waitFor(() => expect(placesOf('child')).toEqual(['parentTask']));

  const pills = [...parentPills('child'), ...parentPills('orphan')];
  list.storeColumns([
    { id: 'parentTask' },
    { id: 'dueDate' },
    { id: 'assignees' },
  ]);
  await waitFor(() => expect(list.columns('child').row).toContain('assignees'));
  const after = [...parentPills('child'), ...parentPills('orphan')];
  expect(after).toHaveLength(2);
  after.forEach((pill, index) => expect(pill).toBe(pills[index]));
});

it('draws the rows as before in the list layout: no thread line and no level', async () => {
  const list = await mountTaskList(FAMILY, 'list');

  expect(list.rowIds()).toEqual(FAMILY_ROWS);
  expect(list.levels()).toEqual([null, null, null, null, null]);
  expect(list.branch('parent')).toBeNull();

  // Left keeps collapsing the group.
  await list.press('ArrowLeft');
  expect(list.rowIds()).toEqual([GROUP_ROW]);
});

it("opens the composer for a subtask of the right-clicked task, and shows that task's subtasks", async () => {
  const list = await mountTaskList(FAMILY, 'tree');
  await list.click(list.branch('child')!);
  expect(list.rowIds()).not.toContain(rowOf('grandchild'));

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

  await list.click(list.branch('child')!);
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

it('opens the composer for a subtask from the list layout too', async () => {
  const list = await mountTaskList(FAMILY, 'list');

  await list.openRowMenu('child');
  // No row changes under the menu here, so jsdom keeps it mounted: pick
  // without waiting for it to close.
  fireEvent(
    list.menuItem('Add subtask')!,
    new MouseEvent('pointerup', { bubbles: true, button: 0 })
  );

  expect(list.popovers()).toMatchObject([
    { type: 'component', id: 'task-compose' },
  ]);
});

it('offers no Add subtask in a host that creates no tasks', async () => {
  const list = await mountTaskList(FAMILY, 'tree', {
    scopeKey: 'initiative:project:tasks',
  });

  await list.openRowMenu('child');
  expect(list.menuItem('Add subtask')).toBeNull();
});

it('offers no Add subtask for a selection of tasks: a subtask has one parent', async () => {
  const list = await mountTaskList(FAMILY, 'tree');
  list.select('parent');
  list.select('child');
  expect(list.selectedRowIds()).toEqual([rowOf('parent'), rowOf('child')]);

  await list.openRowMenu('child');
  expect(list.menuItem('Add subtask')).toBeNull();
});

it("makes a task dropped on a task's row its subtask, and shows that task's subtasks", async () => {
  const list = await mountTaskList(FAMILY, 'tree');
  await list.click(list.branch('child')!);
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

it('shows a ghost of the dragged task right under the row the pointer is on, not where the sort puts it', async () => {
  // Sorted early, parent, child, late: `late` sorts after `child`.
  const list = await mountTaskList(
    [task('early'), task('parent'), task('child', 'parent'), task('late')],
    'tree'
  );

  await list.drag('late', 'parent', { hold: true });
  // The list shows a drop once the pointer rests on it.
  await waitFor(() =>
    expect(list.rowsAndGhosts()).toEqual([
      rowOf('early'),
      rowOf('parent'),
      'ghost of late',
      rowOf('child'),
      rowOf('late'),
    ])
  );
  expect(list.dropLine()).toBe('moves on ghost of late');
  fireEvent.mouseUp(window, { button: 0 });

  // In the first column of `parent`: a top-level task, after all of `parent`.
  await list.drag('child', 'parent', { column: 0, hold: true });
  await waitFor(() =>
    expect(list.rowsAndGhosts()).toEqual([
      rowOf('early'),
      rowOf('parent'),
      rowOf('child'),
      'ghost of child',
      rowOf('late'),
    ])
  );
});

it('marks the dragged row, with no ghost, while a drop would change nothing', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  // Right of every column on its own subtask: it stays under its parent.
  await list.drag('child', 'grandchild', { hold: true });

  await waitFor(() =>
    expect(list.rowsAndGhosts()).toEqual(FAMILY_ROWS.slice(1))
  );
  // The line runs down the dragged task and the subtask under it.
  expect(list.dropLine()).toBe(
    `stays on ${rowOf('child')}, ${rowOf('grandchild')}`
  );
});

it('shows the subtasks of a dragged task under its ghost, with one line down all of them', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  await list.drag('child', 'other', { hold: true });

  await waitFor(() =>
    expect(list.rowsAndGhosts()).toEqual([
      ...FAMILY_ROWS.slice(1),
      'ghost of child',
      'ghost of grandchild',
    ])
  );
  expect(list.dropLine()).toBe('moves on ghost of child, ghost of grandchild');
  fireEvent.mouseUp(window, { button: 0 });

  // Only the dragged task gets a new parent. Its subtask stays its subtask.
  await waitFor(() =>
    expect(parentTaskSaves).toEqual([{ taskId: 'child', parentId: 'other' }])
  );
});

it('picks the new parent from the indent column under the pointer', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  // On grandchild's row: column 2 is its own, column 1 its parent's.
  await list.drag('other', 'grandchild', { column: 2 });
  await list.drag('other', 'grandchild', { column: 1 });

  await waitFor(() =>
    expect(parentTaskSaves).toEqual([
      { taskId: 'other', parentId: 'child' },
      { taskId: 'other', parentId: 'parent' },
    ])
  );
});

it('makes a subtask a top-level task when it is dropped in the first column', async () => {
  const list = await mountTaskList(FAMILY, 'tree');

  await list.drag('grandchild', 'child', { column: 0, hold: true });
  await waitFor(() =>
    expect(list.rowsAndGhosts()).toEqual([
      ...FAMILY_ROWS.slice(1, 4),
      'ghost of grandchild',
      rowOf('other'),
    ])
  );
  fireEvent.mouseUp(window, { button: 0 });

  await waitFor(() =>
    expect(parentTaskSaves).toEqual([{ taskId: 'grandchild', parentId: null }])
  );
});

it.each([
  ['off', false],
  ['on', true],
])(
  'draws an unmodified list as it always has, with the task columns flag %s: the checkbox, the title, then the built-in columns on the same grid',
  async (_name, flag) => {
    await setTaskColumnsFlag(flag);
    const list = await mountTaskList([task('only')], 'list');

    const columns = [
      'indicator',
      'content',
      'dueDate',
      'initiative',
      'assignees',
      'tags',
      'timestamp',
      'createdBy',
    ];
    expect(list.columns('only')).toEqual({ header: columns, row: columns });
    expect(list.chosenColumns.enabled()).toBe(flag);
    expect(list.chosenColumns.modified()).toBe(false);
    // One resize handle for the title and one per column, and none without the flag.
    expect(list.view.queryAllByRole('separator')).toHaveLength(flag ? 7 : 0);
    // The grid as it was before a person could choose columns.
    expect(list.gridTemplate(false)).toEqual({
      'grid-template-columns':
        '1rem minmax(0, 100%) var(--task-col-due-date, 8.5rem) var(--task-col-initiative, 8rem) var(--task-col-assignees, 7rem) var(--task-col-tags, 11rem) var(--task-col-timestamp, 5rem) var(--task-col-created-by, 7rem)',
      'grid-template-areas':
        '"indicator content dueDate initiative assignees tags timestamp createdBy"',
    });
  }
);

it('leaves out the Project and Assignees columns a host hides, in the header and the rows', async () => {
  const list = await mountTaskList([task('only')], 'list', {
    hideTaskProject: true,
    hideTaskAssignees: true,
  });

  const columns = [
    'indicator',
    'content',
    'dueDate',
    'tags',
    'timestamp',
    'createdBy',
  ];
  expect(list.columns('only')).toEqual({ header: columns, row: columns });
});

/** A signed-in viewer: the property definitions are read only for one. */
function signIn() {
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: 'macro|viewer@example.com',
    authenticated: true,
  });
}

it("draws the chosen columns in their order, a custom property among them under its name and with its option's label", async () => {
  await setTaskColumnsFlag(true);
  signIn();
  const list = await mountTaskList([STAGED, task('plain')], 'list');

  list.storeColumns([
    { id: 'assignees' },
    { id: STAGE_COLUMN },
    { id: 'dueDate' },
  ]);

  const columns = [
    'indicator',
    'content',
    'assignees',
    STAGE_COLUMN,
    'dueDate',
  ];
  await waitFor(() =>
    expect(list.columns('staged')).toEqual({ header: columns, row: columns })
  );
  expect(list.columns('plain').row).toEqual(columns);
  expect(list.view.getByRole('columnheader', { name: 'Stage' })).toBe(
    list.view.getAllByRole('columnheader')[3]
  );
  const stageCell = (taskId: string, name: string) =>
    within(list.row(taskId)).queryByRole('button', { name });
  expect(stageCell('staged', 'Stage: Design')).not.toBeNull();
  // A task without the value still has the cell, empty, to set it from.
  expect(stageCell('plain', 'Stage')).not.toBeNull();
  expect(list.gridTemplate(true)).toEqual({
    'grid-template-columns': `1rem var(--task-table-title) var(--task-column-assignees) var(--task-column-property-${STAGE}) var(--task-column-dueDate) var(--task-table-end)`,
    'grid-template-areas': `"indicator content assignees property-${STAGE} dueDate ."`,
  });
});

it('redraws no row and no cell for a width preview: the list root changes, and the handle reports the width', async () => {
  await setTaskColumnsFlag(true);
  const list = await mountTaskList(FAMILY, 'tree');
  list.storeColumns([{ id: 'dueDate' }, { id: 'assignees' }]);
  await waitFor(() =>
    expect(list.columns('parent').row).toEqual([
      'indicator',
      'content',
      'dueDate',
      'assignees',
    ])
  );

  const changes = list.watchChanges();
  list.chosenColumns.previewWidth('dueDate', 200);
  list.chosenColumns.previewWidth('dueDate', 240);

  expect(list.chosenColumns.shown().map((column) => column.width)).toEqual([
    240, 152,
  ]);
  const { attributes, built } = changes.stop();
  expect(built).toEqual([]);
  // Each preview sets four variables on the root: the column's width, the
  // room after the last column, the overflow past the list, and the width
  // of the whole table.
  expect(attributes.filter((change) => change.on === 'list')).toEqual(
    Array(8).fill({ on: 'list', name: 'style' })
  );
  expect(attributes.filter((change) => change.on !== 'list')).toEqual([
    { on: 'dueDate resize handle', name: 'aria-valuenow' },
    { on: 'dueDate resize handle', name: 'aria-valuenow' },
  ]);
});

it('resizes a column from the handle on its header: 50 pointer moves store one layout, redraw no row and sort nothing', async () => {
  await setTaskColumnsFlag(true);
  const list = await mountTaskList(FAMILY, 'tree');
  list.storeColumns([{ id: 'dueDate' }, { id: 'assignees' }]);
  await waitFor(() => expect(list.columns('parent').row).toHaveLength(4));
  const sortBefore = list.sort();
  const columnWrites = list.countColumnWrites();
  const changes = list.watchChanges();

  list.dragResizeHandle('Due date', 50);

  expect(list.storedColumns()).toEqual([
    { id: 'dueDate', width: 194 },
    { id: 'assignees' },
  ]);
  expect(columnWrites()).toBe(1);
  const { attributes, built } = changes.stop();
  expect(built).toEqual([]);
  expect(new Set(attributes.map((change) => change.on))).toEqual(
    new Set(['list', 'dueDate resize handle'])
  );
  expect(list.sort()).toEqual(sortBefore);
});

it("builds only the new column's cells when one more column shows, and rebuilds no row", async () => {
  await setTaskColumnsFlag(true);
  signIn();
  const list = await mountTaskList([STAGED, task('plain')], 'list');
  list.storeColumns([{ id: 'dueDate' }, { id: 'assignees' }]);
  await waitFor(() => expect(list.columns('staged').row).toHaveLength(4));
  const rowsBefore = [list.row('staged'), list.row('plain')];

  // The definitions load for this column, which gives the list every
  // built-in column again as a new object.
  const changes = list.watchChanges();
  list.storeColumns([
    { id: 'dueDate' },
    { id: 'assignees' },
    { id: STAGE_COLUMN },
  ]);
  await waitFor(() =>
    expect(list.columns('staged').row).toContain(STAGE_COLUMN)
  );

  expect(new Set(changes.stop().built)).toEqual(new Set([STAGE_COLUMN]));
  expect([list.row('staged'), list.row('plain')]).toEqual(rowsBefore);
  expect(list.row('staged')).toBe(rowsBefore[0]);
});

it('moves a column to where its dragged header is dropped, in the header and in every row', async () => {
  await setTaskColumnsFlag(true);
  const list = await mountTaskList(FAMILY, 'tree');
  list.storeColumns([
    { id: 'dueDate' },
    { id: 'initiative' },
    { id: 'assignees' },
  ]);
  await waitFor(() => expect(list.columns('parent').row).toHaveLength(5));
  const sortBefore = list.sort();

  // The left half of Due date, 400px to 600px.
  const landing = await list.dragHeader('Assignees', 450);

  expect(landing).toEqual({ targetId: 'dueDate', edge: 'before' });
  expect(list.storedColumns()).toEqual([
    { id: 'assignees' },
    { id: 'dueDate' },
    { id: 'initiative' },
  ]);
  const columns = [
    'indicator',
    'content',
    'assignees',
    'dueDate',
    'initiative',
  ];
  expect(list.columns('parent')).toEqual({ header: columns, row: columns });
  expect(list.columns('child').row).toEqual(columns);
  expect(list.sort()).toEqual(sortBefore);
});

it('takes no dropped column on the title: no insertion line, and the order stays', async () => {
  await setTaskColumnsFlag(true);
  const list = await mountTaskList(FAMILY, 'tree');
  const stored = [{ id: 'dueDate' }, { id: 'initiative' }, { id: 'assignees' }];
  list.storeColumns(stored);
  await waitFor(() => expect(list.columns('parent').row).toHaveLength(5));

  // The title, 200px to 400px.
  const landing = await list.dragHeader('Assignees', 300);

  expect(landing).toBeNull();
  expect(list.storedColumns()).toEqual(stored);
});

it('keeps the focus on a resize handle whose Right key sets the layout of an unmodified list', async () => {
  await setTaskColumnsFlag(true);
  const list = await mountTaskList(FAMILY, 'tree');
  expect(list.storedColumns()).toBeUndefined();
  list.view.getByRole('separator', { name: 'Resize Due date' }).focus();

  fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' });

  expect(list.storedColumns()).toBeDefined();
  // The header moved into the scroller: the new header's handle has the focus.
  expect(document.activeElement).toBe(
    list.view.getByRole('separator', { name: 'Resize Due date' })
  );
});

it('moves the focused column one place on Alt+Right and keeps the focus, which sets the layout of an unmodified list', async () => {
  await setTaskColumnsFlag(true);
  const list = await mountTaskList(FAMILY, 'tree');
  expect(list.storedColumns()).toBeUndefined();
  const sortButton = within(
    list.view.getByRole('columnheader', { name: 'Due date' })
  ).getByRole('button', { name: 'Due date' });
  sortButton.focus();

  fireEvent.keyDown(sortButton, { key: 'ArrowRight', altKey: true });

  expect(list.storedColumns()).toEqual([
    { id: 'initiative' },
    { id: 'dueDate' },
    { id: 'assignees' },
    { id: 'tags' },
    { id: 'timestamp' },
    { id: 'createdBy' },
  ]);

  // The focus is still in the moved header, so the next press moves it again.
  fireEvent.keyDown(document.activeElement!, {
    key: 'ArrowRight',
    altKey: true,
  });

  expect(list.columns('parent').header).toEqual([
    'indicator',
    'content',
    'initiative',
    'assignees',
    'dueDate',
    'tags',
    'timestamp',
    'createdBy',
  ]);
});

it('opens the header menu on a right-click, which sorts, resizes and moves nothing; its Sort items set the sort', async () => {
  await setTaskColumnsFlag(true);
  const list = await mountTaskList(FAMILY, 'tree');
  const sortBefore = list.sort();
  const dueDate = within(
    list.view.getByRole('columnheader', { name: 'Due date' })
  ).getByRole('button', { name: 'Due date' });

  // jsdom runs no animation: a menu with one would never close.
  const menuStyles = document.createElement('style');
  menuStyles.textContent = '[role=menu] { animation-name: none; }';
  document.head.append(menuStyles);
  onTestFinished(() => menuStyles.remove());

  fireEvent.mouseDown(dueDate, { button: 2 });
  fireEvent.contextMenu(dueDate, { button: 2 });
  await screen.findByRole('menu');

  expect(list.sort()).toEqual(sortBefore);
  expect(list.storedColumns()).toBeUndefined();
  await list.pick(
    screen.getByRole('menuitemradio', { name: 'Sort descending' })
  );
  expect(list.sort()).toEqual([{ id: 'due_date_latest', reversed: false }]);

  // Updated runs newest first: ascending is its reverse.
  fireEvent.contextMenu(list.view.getByRole('button', { name: 'Updated' }));
  await list.pick(
    await screen.findByRole('menuitemradio', { name: 'Sort ascending' })
  );
  expect(list.sort()).toEqual([{ id: 'updated_at', reversed: true }]);
});

it('opens the header menu on Shift+F10, and a move from it keeps the focus in the moved header', async () => {
  await setTaskColumnsFlag(true);
  const list = await mountTaskList(FAMILY, 'tree');
  const dueDateButton = () =>
    within(list.view.getByRole('columnheader', { name: 'Due date' })).getByRole(
      'button',
      { name: 'Due date' }
    );
  dueDateButton().focus();

  fireEvent.keyDown(dueDateButton(), { key: 'F10', shiftKey: true });
  await list.pick(await screen.findByRole('menuitem', { name: 'Move right' }));

  expect(list.columns('parent').header).toEqual([
    'indicator',
    'content',
    'initiative',
    'dueDate',
    'assignees',
    'tags',
    'timestamp',
    'createdBy',
  ]);
  // The first layout drew a new header: its Due date button has the focus.
  await waitFor(() => expect(document.activeElement).toBe(dueDateButton()));
});
