// The real layout switcher and task list over five synthetic tasks. The
// tasks data source, the split shell around the list and HTTP are replaced.
import '../../../src/index.css';
import { TasksControls } from '@app/features/tasks-view/components/TasksControls';
import { TasksContent } from '@app/features/tasks-view/tasks-content';
import { TasksViewProvider } from '@app/features/tasks-view/tasks-view-context';
import {
  groupSource,
  task,
} from '@app/features/tasks-view/tests/task-tree-source';
import type { TasksViewState } from '@app/features/tasks-view/types';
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
import { enableTaskTree } from '@core/constant/featureFlags';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import type { BlockOrchestrator } from '@core/orchestrator';
import { fireAndForget } from '@core/util/fireAndForget';
import type { NotificationSource } from '@notifications';
import { TagSetsProvider } from '@property/tags/tag-sets-context';
import { queryClient } from '@queries/client';
import { MutationUndoProvider } from '@queries/undo';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createRoot } from 'solid-js';
import { render } from 'solid-js/web';
import { ABSENT_PARENT } from './data';

// In the order the list layout shows them. The tree layout nests them:
// parent > (child-two, child-one > grandchild), then orphan.
const TASKS = [
  task('grandchild', 'child-one'),
  task('child-two', 'parent'),
  task('parent'),
  task('orphan', ABSENT_PARENT),
  task('child-one', 'parent'),
];

// `?flag=off` is a person without the flag; `?layout=tree` is a stored Tree
// layout, as a saved view or a link gives it.
const search = new URLSearchParams(location.search);
enableTaskTree.override = search.get('flag') !== 'off';
const layout: TasksViewState['layout'] =
  search.get('layout') === 'tree' ? 'tree' : 'list';

// The list reads only these parts of the split shell and the notification feed.
const manager: Partial<SplitManager> = {
  registerOpenViews: () => () => {},
  findOpenView: () => undefined,
  returnFocus: () => {},
  splits: () => [],
  getSplitByContent: () => undefined,
  canAppendSplit: () => false,
  createPopoverSplit: () => undefined,
};
const handle: Partial<SplitHandle> = {
  content: () => ({ type: 'component', id: 'tasks' }),
  currentEntryState: () => undefined,
  registerEntryStateCaptor: () => () => {},
};
const notifications: Partial<NotificationSource> = {
  notificationsByEntity: () => ({}),
  mutedEntities: () => [],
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
                                initialState={{ layout, groupBy: 'status' }}
                                sourceFactory={(_state, options) =>
                                  groupSource(TASKS, options)
                                }
                              >
                                <header class="flex items-center justify-end gap-2 p-2">
                                  <TasksControls />
                                </header>
                                <ItemDndProvider>
                                  <TasksContent />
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

async function mount() {
  setGlobalSplitManager(manager as SplitManager);
  await router.ready;
  const root = document.getElementById('root');
  if (!root) throw new Error('Missing fixture root');
  render(() => <TaskTreeFixture />, root);
}
fireAndForget(mount(), 'task tree fixture');
