import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  type Entry,
  routeParams,
  type SplitLocation,
  SplitRouter,
  type SplitRouterMiddleware,
  type SplitRoutes,
  usePane,
  useSplitRouter,
} from '@app/lib/split-router';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { paneRoute } from '@app/routes/app-route';
import {
  agentsRoute,
  agentsViewRoute,
  appRoute,
  calendarSplitRoute,
  channelDetailRoute,
  channelsSplitRoute,
  driveSplitRoute,
  driveTabRoute,
  homeSplitRoute,
  notFoundRoute,
  projectDetailRoute,
  projectTaskRoute,
  searchRoute,
  taskDetailRoute,
  tasksProjectsRoute,
  tasksSplitRoute,
} from '@app/routes/routes';
import { navigateToSidebarView } from '@components/app/app-sidebar/sidebar';
import type { BlockOrchestrator } from '@core/orchestrator';
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal, For, type Setter, Show } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SplitLayoutContext } from '../context';
import { useEntryState } from '../entry-state';
import {
  createSplitLayout,
  SplitEvent,
  type SplitManager,
} from '../layoutManager';
import { useSplitPanelOrThrow } from '../layoutUtils';
import { createAppPanePolicy } from '../split-router/app-pane-policy';
import {
  resolveContentLocation,
  splitContentFromLocation,
} from '../split-router/legacy-route';
import { useViewRestoration } from '../view-restoration';
import { viewRestorationKey } from '../view-restoration-key';

const mocks = vi.hoisted(() => ({
  manager: undefined as SplitManager | undefined,
  account: (): string | undefined => 'account-one',
  selection: (): string[] => [],
  setSelection: undefined as Setter<string[]> | undefined,
  retaining: (): boolean => true,
  mountCauses: [] as string[],
  resumeState: undefined as
    | ((
        state: Record<string, unknown> | undefined,
        location: SplitLocation
      ) => Record<string, unknown> | undefined)
    | undefined,
}));

vi.mock('../layoutUtils', async () => {
  const { usePane } = await import('@app/lib/split-router');
  return {
    useSplitPanelOrThrow() {
      const pane = usePane()();
      const manager = mocks.manager;
      const id = manager
        ?.splits()
        .find((split) => split.id.toString() === pane.toString())?.id;
      const handle = id && manager?.getSplit(id);
      if (!handle) throw new Error('Missing test split');
      return { handle };
    },
  };
});
vi.mock('../componentRegistry', () => ({
  resolveComponent: () => ({ element: () => null, initialMeta: {} }),
}));
vi.mock('@core/constant/allBlocks', () => ({
  isBlockAlias: () => false,
  resolveBlockAlias: (type: string) => type,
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

function EntrySelection() {
  const { handle } = useSplitPanelOrThrow();
  mocks.mountCauses.push(handle.lastNavigationCause());
  const [selection, setSelection] = useEntryState<string[]>('view.selection', {
    default: [],
  });
  mocks.selection = selection;
  mocks.setSelection = setSelection;
  return null;
}

function RememberedView() {
  useViewRestoration(undefined, { resumeState: mocks.resumeState });
  const pane = usePane();
  const router = useSplitRouter();
  const key = () => {
    const location = router.entry(pane())!.location;
    return viewRestorationKey(splitContentFromLocation(location).id, location);
  };
  // Like the Tasks route, keep retention mounted while each destination owns
  // a fresh stateful subtree when switching between Tasks and Projects.
  return (
    <Show keyed when={key()}>
      {(_key) => <EntrySelection />}
    </Show>
  );
}

function AuthenticatedView() {
  return (
    <Show when={mocks.account() && mocks.retaining()}>
      <RememberedView />
    </Show>
  );
}

function setup(
  url = '/channels/channel-one',
  options: {
    stacked?: boolean;
    retainChannels?: boolean;
    account?: string | null;
    middleware?: readonly SplitRouterMiddleware[];
  } = {}
) {
  let router!: ReturnType<typeof createSplitRouter>;
  let manager!: SplitManager;
  const [account, setAccount] = createSignal<string | undefined>(
    options.account === null ? undefined : (options.account ?? 'account-one')
  );
  mocks.account = account;
  const [retaining, setRetaining] = createSignal(true);
  mocks.retaining = retaining;
  render(() => {
    const routes: SplitRoutes = {
      definitions: [
        {
          ...appRoute,
          component: () => <SplitRouter.Outlet />,
          children: [
            homeSplitRoute,
            { ...agentsRoute, component: AuthenticatedView },
            { ...agentsViewRoute, component: AuthenticatedView },
            { ...calendarSplitRoute, component: AuthenticatedView },
            {
              ...channelsSplitRoute,
              component:
                options.retainChannels === false
                  ? () => null
                  : AuthenticatedView,
              children: [channelDetailRoute],
            },
            {
              ...driveSplitRoute,
              component: AuthenticatedView,
              children: [driveTabRoute],
            },
            {
              ...tasksSplitRoute,
              component: AuthenticatedView,
              children: [
                taskDetailRoute,
                tasksProjectsRoute,
                {
                  ...projectDetailRoute,
                  children: [projectTaskRoute],
                },
              ],
            },
            { ...searchRoute, component: AuthenticatedView },
            notFoundRoute,
          ],
        },
      ],
      defaultRoute: () => paneRoute({ id: 'view-home', params: {} }),
    };
    router = createSplitRouter({
      routes,
      history: createMemoryHistory(url),
      paneStore: createMemoryPaneStore<Entry>(),
      middleware: options.middleware,
      policy: createAppPanePolicy({
        manager: () => manager,
        toContent: splitContentFromLocation,
        defaultLocation: () => ({ route: routes.defaultRoute() }),
        stacked: () => options.stacked ?? false,
      }),
    });
    const orchestrator = {
      isBlockMounted: () => false,
      createBlockInstance: vi.fn(),
    } as unknown as BlockOrchestrator;
    manager = createSplitLayout(orchestrator, {
      router,
      toLocation: (content) => resolveContentLocation(router.routes, content),
      toContent: splitContentFromLocation,
      stacked: () => options.stacked ?? false,
      sessionKey: account,
    });
    mocks.manager = manager;
    return (
      <SplitRouterProvider router={router}>
        <SplitLayoutContext.Provider value={{ manager }}>
          <For each={router.panes()}>
            {(pane) => <SplitRouter.Outlet pane={pane} />}
          </For>
        </SplitLayoutContext.Provider>
      </SplitRouterProvider>
    );
  });
  return { router, manager, setAccount, setRetaining };
}

afterEach(() => {
  cleanup();
  mocks.manager = undefined;
  mocks.setSelection = undefined;
  mocks.mountCauses = [];
  mocks.resumeState = undefined;
});

describe('navigation cause', () => {
  it('is already the history step when a view mounts on Back and Forward', async () => {
    const { router } = setup();
    const pane = router.panes()[0]!;
    await router.navigatePane(pane, '/search');
    mocks.mountCauses = [];

    await router.navigatePane(pane, -1);
    await router.navigatePane(pane, 1);

    expect(mocks.mountCauses).toEqual(['history-back', 'history-forward']);
  });
});

describe('opt-in view restoration', () => {
  describe.each([
    { view: 'channels', detail: '/channels/channel-one', targetIndex: 0 },
    { view: 'channels', detail: '/channels/channel-one', targetIndex: 1 },
    { view: 'tasks', detail: '/tasks/task-one', targetIndex: 0 },
    { view: 'tasks', detail: '/tasks/task-one', targetIndex: 1 },
  ])('$view list in pane $targetIndex', ({ view, detail, targetIndex }) => {
    it.each([false, true])(
      'keeps the existing detail independent (explicit handle: %s)',
      async (explicitHandle) => {
        const url = targetIndex === 0 ? `/home/~${detail}` : `${detail}/~/home`;
        const { router, manager } = setup(url);
        const detailIndex = 1 - targetIndex;
        const targetPane = router.panes()[targetIndex]!;
        const detailPane = router.panes()[detailIndex]!;
        const target = manager.getSplit(manager.splits()[targetIndex]!.id)!;
        const existing = manager.getSplit(manager.splits()[detailIndex]!.id)!;
        const detailEntry = router.entry(detailPane);
        manager.activateSplit(explicitHandle ? existing.id : target.id);

        manager.openWithSplit(
          { type: 'component', id: view },
          {
            resume: true,
            allowDuplicate: true,
            handle: explicitHandle ? target : undefined,
          }
        );
        await router.settled();

        expect(
          router.entry(targetPane)?.location.route.matches.at(-1)?.id
        ).toBe(`view-${view}`);
        expect(router.entry(detailPane)).toBe(detailEntry);
        expect(manager.activeSplit()?.id).toBe(target.id);
        expect(router.panes()).toHaveLength(2);
        await router.navigatePane(targetPane, -1);
        expect(
          router.entry(targetPane)?.location.route.matches.at(-1)?.id
        ).toBe('view-home');
        expect(router.entry(detailPane)).toBe(detailEntry);
      }
    );
  });

  it('opens the list when a remembered channel is held by another pane preview', async () => {
    const { router, manager } = setup();
    const leftPane = router.panes()[0]!;
    await router.navigatePane(leftPane, '/home');
    await router.open('/drive', { newPane: true });
    const rightPane = router.panes()[1]!;
    const left = manager.getSplit(manager.splits()[0]!.id)!;
    const activate = vi.fn();
    const owner = Symbol('preview');
    const unregister = router.claims.register(() => [
      {
        owner,
        pane: rightPane,
        claim: 'block:channel:channel-one',
        activate,
      },
    ]);

    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true, allowDuplicate: true, handle: left }
    );
    await router.settled();

    expect(router.entry(leftPane)?.location.route.matches.at(-1)?.id).toBe(
      'view-channels'
    );
    expect(activate).not.toHaveBeenCalled();
    unregister();
  });

  it('finds the pane holding a hosted detail and brings it up with the keyboard when the list opens it again', async () => {
    const { router, manager } = setup('/home/~/channels/channel-one');
    const [, holderPane] = router.panes();
    const [list, holder] = manager.splits();
    const unregister = router.claims.register(() => [
      {
        owner: holderPane!,
        pane: holderPane!,
        claim: 'block:channel:channel-one',
        activate: () => manager.activateSplit(holder!.id),
      },
    ]);
    // The channel as Channels hosts it, as a hosted detail opens.
    const channel = {
      type: 'component',
      id: 'channels',
      entryMetadata: {
        route: paneRoute(
          { id: channelsSplitRoute.id, params: {} },
          { id: channelDetailRoute.id, params: { channelId: 'channel-one' } }
        ),
      },
    } as const;
    expect(manager.paneShowing(channel, list!.id)?.id).toBe(holder!.id);
    expect(manager.paneShowing(channel, holder!.id)).toBeUndefined();
    manager.activateSplit(list!.id);

    // An open that doesn't ask for the keyboard brings the split up only.
    manager.openWithSplit(channel, {
      activate: true,
      handle: manager.getSplit(list!.id),
      allowDuplicate: false,
      search: {},
    });
    await router.settled();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(manager.activeSplitId()).toBe(holder!.id);
    expect(manager.events()?.type).not.toBe(SplitEvent.ReturnFocus);

    // A Shift open from the list: no duplicate, so the claim yields, and the
    // split it brings up takes the keyboard.
    manager.activateSplit(list!.id);
    manager.openWithSplit(channel, {
      activate: true,
      handle: manager.getSplit(list!.id),
      allowDuplicate: false,
      focusShownPane: true,
      search: {},
    });
    await router.settled();
    await new Promise((resolve) => setTimeout(resolve, 10));

    expect(router.panes()).toHaveLength(2);
    expect(manager.activeSplitId()).toBe(holder!.id);
    expect(manager.events()?.type).toBe(SplitEvent.ReturnFocus);
    unregister();
  });

  it('restores nested location, search, and UI state through existing layout navigation', async () => {
    const { router, manager } = setup();
    const pane = router.panes()[0]!;
    await router.updateSearch(pane, 'channels', { tab: ['unread'] });
    mocks.setSelection?.(['message-one']);
    manager.openWithSplit({ type: 'component', id: 'home' }, { resume: true });
    await router.settled();
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)).toMatchObject({
      id: 'channels-channel',
      params: { channelId: 'channel-one' },
    });
    expect(router.entry(pane)?.location.search).toEqual({
      channels: { tab: ['unread'] },
    });
    expect(mocks.selection()).toEqual(['message-one']);
    expect(manager.activeSplit()?.canGoBack()).toBe(true);
  });

  it("resumes with the state the view gives a resume, leaving the history entry's own", async () => {
    mocks.resumeState = (state, location) => ({
      ...state,
      'view.selection': [`resumed:${routeParams(location.route).channelId}`],
    });
    const { router, manager } = setup();
    const pane = router.panes()[0]!;
    mocks.setSelection?.(['message-one']);
    manager.openWithSplit({ type: 'component', id: 'home' }, { resume: true });
    await router.settled();

    await router.navigatePane(pane, -1);
    expect(mocks.selection()).toEqual(['message-one']);

    await router.navigatePane(pane, 1);
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)).toMatchObject({
      id: 'channels-channel',
      params: { channelId: 'channel-one' },
    });
    expect(mocks.selection()).toEqual(['resumed:channel-one']);
  });

  it('does not retain a view without the hook', async () => {
    const { router, manager } = setup('/channels/channel-one', {
      retainChannels: false,
    });
    const pane = router.panes()[0]!;
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)?.id).toBe(
      'view-channels'
    );
  });

  it('restores Tasks and Projects to their own dock destinations', async () => {
    const { router, manager } = setup('/tasks/task-one');
    const pane = router.panes()[0]!;
    mocks.setSelection?.(['task-selection']);
    await router.navigatePane(pane, '/tasks/projects');
    expect(
      manager.viewState.get('tasks')?.location.route.matches.at(-1)?.id
    ).toBe('tasks-task');
    mocks.setSelection?.(['project-selection']);
    await router.navigatePane(pane, '/home');

    manager.openWithSplit({ type: 'component', id: 'tasks' }, { resume: true });
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)).toMatchObject({
      id: 'tasks-task',
      params: { taskId: 'task-one' },
    });
    expect(mocks.selection()).toEqual(['task-selection']);
    await router.navigatePane(pane, '/home');
    expect(
      manager.viewState.get('projects')?.location.route.matches.at(-1)?.id
    ).toBe('tasks-projects');

    manager.openWithSplit(
      {
        type: 'component',
        id: 'tasks',
        entryMetadata: {
          route: {
            matches: [
              { id: 'view-tasks', params: {} },
              { id: 'tasks-projects', params: { projectsTab: 'projects' } },
            ],
          },
          search: { tasks: { tab: ['projects'] } },
        },
      },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)?.id).toBe(
      'tasks-projects'
    );
    expect(mocks.selection()).toEqual(['project-selection']);
  });

  it('keeps native Projects and Tasks dock restoration independent', async () => {
    const { router, manager } = setup('/tasks/projects', { stacked: true });
    mocks.setSelection?.(['project-selection']);
    manager.replaceAllSplits(
      { type: 'component', id: 'tasks' },
      { resume: true }
    );
    await router.settled();
    expect(
      router.entry(router.panes()[0]!)?.location.route.matches.at(-1)?.id
    ).toBe('view-tasks');
    expect(mocks.selection()).toEqual([]);
    expect(
      manager.viewState.get('projects')?.entryState?.['view.selection']
    ).toEqual(['project-selection']);
    mocks.setSelection?.(['task-selection']);
    manager.replaceAllSplits(
      {
        type: 'component',
        id: 'tasks',
        entryMetadata: {
          route: paneRoute(
            { id: 'view-tasks', params: {} },
            { id: 'tasks-projects', params: { projectsTab: 'projects' } }
          ),
          search: { tasks: { tab: ['projects'] } },
        },
      },
      { resume: true }
    );
    await router.settled();
    expect(
      router.entry(router.panes()[0]!)?.location.route.matches.at(-1)?.id
    ).toBe('tasks-projects');
    expect(mocks.selection()).toEqual(['project-selection']);
    manager.replaceAllSplits(
      { type: 'component', id: 'tasks' },
      { resume: true }
    );
    await router.settled();
    expect(
      router.entry(router.panes()[0]!)?.location.route.matches.at(-1)?.id
    ).toBe('view-tasks');
    expect(mocks.selection()).toEqual(['task-selection']);
  });

  it('does not retain a blocked switch from Tasks to Projects', async () => {
    const { router, manager, setRetaining } = setup('/tasks/task-one');
    const pane = router.panes()[0]!;
    mocks.setSelection?.(['task-selection']);
    router.registerGuard(pane, Number.MAX_SAFE_INTEGER, () => false);
    const before = router.entry(pane);
    await router.navigatePane(pane, '/tasks/projects');
    expect(router.entry(pane)).toBe(before);
    setRetaining(false);
    expect(manager.viewState.get('tasks')).toBeUndefined();
    expect(manager.viewState.get('projects')).toBeUndefined();
  });

  it('captures direct departures but keeps explicit links and new splits fresh', async () => {
    const { router, manager } = setup();
    const pane = router.panes()[0]!;
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(
      router.entry(pane)?.location.route.matches.at(-1)?.params.channelId
    ).toBe('channel-one');
    await router.navigatePane(pane, '/channels/channel-two');
    expect(
      router.entry(pane)?.location.route.matches.at(-1)?.params.channelId
    ).toBe('channel-two');
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true, preferNewSplit: true, allowDuplicate: true }
    );
    await router.settled();
    expect(
      router.entry(router.panes()[1]!)?.location.route.matches.at(-1)?.id
    ).toBe('view-channels');
  });

  it('retains a closed detail as the root, not the previous detail', async () => {
    const { router, manager } = setup();
    const pane = router.panes()[0]!;
    await router.navigatePane(pane, '/channels');
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)?.id).toBe(
      'view-channels'
    );
  });

  it('keeps route schema state separate from runtime state', async () => {
    const { router, manager } = setup('/drive/recent');
    const pane = router.panes()[0]!;
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'documents' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)?.params.tab).toBe(
      'recent'
    );
    await router.navigatePane(pane, '/search', {
      state: { sessionId: 'search-one' },
    });
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'search' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.state).toEqual({ sessionId: 'search-one' });
  });

  it('resumes Calendar focus and Agents conversations with the same hook', async () => {
    const { router, manager } = setup('/calendar/month');
    const pane = router.panes()[0]!;
    await router.updateSearch(pane, 'calendar', { eventId: ['event-one'] });
    await router.navigatePane(pane, '/agents/session-one');
    manager.openWithSplit(
      { type: 'component', id: 'calendar' },
      { resume: true }
    );
    await router.settled();
    expect(
      router.entry(pane)?.location.route.matches.at(-1)?.params.period
    ).toBe('dayGridMonth');
    expect(router.entry(pane)?.location.search?.calendar?.eventId).toEqual([
      'event-one',
    ]);
    manager.openWithSplit(
      { type: 'component', id: 'agents' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)?.params.id).toBe(
      'session-one'
    );
  });

  it('resumes a live native view before replacing its pane stack', async () => {
    const { router, manager } = setup('/channels/channel-one', {
      stacked: true,
    });
    mocks.setSelection?.(['message-one']);
    manager.openWithSplit(
      { type: 'component', id: 'home' },
      { preferNewSplit: true }
    );
    await router.settled();
    const oldPanes = [...router.panes()];
    manager.replaceAllSplits(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(router.panes()).toHaveLength(1);
    const pane = router.panes()[0]!;
    expect(
      router.entry(pane)?.location.route.matches.at(-1)?.params.channelId
    ).toBe('channel-one');
    expect(mocks.selection()).toEqual(['message-one']);
    expect(oldPanes.some((oldPane) => !router.panes().includes(oldPane))).toBe(
      true
    );
  });

  it('prefers the last focused view over another live instance', async () => {
    const { router, manager } = setup();
    const firstPane = router.panes()[0]!;
    await router.open('/channels/channel-two', { newPane: true });
    const firstSplit = manager
      .splits()
      .find((split) => split.id.toString() === firstPane.toString())!;
    manager.activateSplit(firstSplit.id);
    await router.navigatePane(firstPane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(
      router.entry(firstPane)?.location.route.matches.at(-1)?.params.channelId
    ).toBe('channel-one');
  });

  it('retains an opted-in view when its pane closes', async () => {
    const { router, manager } = setup();
    const pane = router.panes()[0]!;
    await router.open('/home', { newPane: true });
    await router.remove(pane);
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(
      router.entry(router.panes()[0]!)?.location.route.matches.at(-1)?.params
        .channelId
    ).toBe('channel-one');
  });

  it('never publishes a snapshot when a later guard refuses navigation', async () => {
    const { router, manager, setRetaining } = setup();
    const pane = router.panes()[0]!;
    router.registerGuard(pane, Number.MAX_SAFE_INTEGER, () => false);
    const previous = router.entry(pane);
    await router.navigatePane(pane, '/home');
    expect(router.entry(pane)).toBe(previous);
    setRetaining(false);
    expect(manager.viewState.get('channels')).toBeUndefined();
  });

  it('never publishes a snapshot when middleware cancels navigation', async () => {
    const { router, manager, setRetaining } = setup('/channels/channel-one', {
      middleware: [
        ({ to, cancel }) =>
          to.location.route.matches.at(-1)?.id === 'view-home'
            ? cancel()
            : undefined,
      ],
    });
    const pane = router.panes()[0]!;
    const previous = router.entry(pane);
    await router.navigatePane(pane, '/home');
    expect(router.entry(pane)).toBe(previous);
    setRetaining(false);
    expect(manager.viewState.get('channels')).toBeUndefined();
  });

  it('discards a staged snapshot if the account changes before commit', async () => {
    const entered = Promise.withResolvers<void>();
    const release = Promise.withResolvers<void>();
    const { router, manager, setAccount } = setup('/channels/channel-one', {
      middleware: [
        ({ to }) => {
          if (to.location.route.matches.at(-1)?.id !== 'view-home') return;
          entered.resolve();
          return release.promise;
        },
      ],
    });
    const pane = router.panes()[0]!;
    const pending = router.navigatePane(pane, '/home');
    await entered.promise;
    setAccount('account-two');
    release.resolve();
    await pending;
    expect(manager.viewState.get('channels')).toBeUndefined();
  });

  it('keeps an initial URL eligible after authentication resolves', async () => {
    const { router, manager, setAccount } = setup('/channels/channel-one', {
      account: null,
    });
    const pane = router.panes()[0]!;
    setAccount('account-one');
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(
      router.entry(pane)?.location.route.matches.at(-1)?.params.channelId
    ).toBe('channel-one');
  });

  it('does not share retained or live entries across account changes', async () => {
    const { router, manager, setAccount } = setup();
    const pane = router.panes()[0]!;
    setAccount('account-two');
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)?.id).toBe(
      'view-channels'
    );
  });

  it('keeps rewritten entries owned by their original account', async () => {
    const { router, manager, setAccount } = setup();
    const pane = router.panes()[0]!;
    const entryId = router.entry(pane)?.id;
    setAccount('account-two');
    await router.updateSearch(
      pane,
      'channels',
      { tab: ['unread'] },
      { history: 'replace' }
    );
    expect(router.entry(pane)?.id).toBe(entryId);
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)?.id).toBe(
      'view-channels'
    );
  });

  it('retains new entries after an account change without remounting the view', async () => {
    const { router, manager, setAccount } = setup();
    const pane = router.panes()[0]!;
    setAccount('account-two');
    await router.navigatePane(pane, '/channels/channel-two');
    await router.navigatePane(pane, '/home');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(
      router.entry(pane)?.location.route.matches.at(-1)?.params.channelId
    ).toBe('channel-two');
  });

  it('clears a saved snapshot on sign-out', async () => {
    const { router, manager, setAccount } = setup();
    const pane = router.panes()[0]!;
    await router.navigatePane(pane, '/home');
    expect(manager.viewState.get('channels')).toBeDefined();
    setAccount(undefined);
    expect(manager.viewState.get('channels')).toBeUndefined();
    setAccount('account-one');
    manager.openWithSplit(
      { type: 'component', id: 'channels' },
      { resume: true }
    );
    await router.settled();
    expect(router.entry(pane)?.location.route.matches.at(-1)?.id).toBe(
      'view-channels'
    );
  });
});

describe('Search from the sidebar', () => {
  const routeId = (router: ReturnType<typeof setup>['router'], index: number) =>
    router.entry(router.panes()[index]!)?.location.route.matches.at(-1)?.id;

  it('starts empty after leaving a search, which Back still returns to', async () => {
    const { router, manager } = setup('/home');
    const pane = router.panes()[0]!;
    await router.navigatePane(pane, '/search');
    mocks.setSelection?.(['quarterly']);
    await router.navigatePane(pane, '/home');

    navigateToSidebarView({
      viewId: 'search',
      shiftKey: false,
      openWithSplit: manager.openWithSplit,
    });
    await router.settled();
    expect(routeId(router, 0)).toBe('view-search');
    expect(mocks.selection()).toEqual([]);

    await router.navigatePane(pane, -1);
    await router.navigatePane(pane, -1);
    expect(routeId(router, 0)).toBe('view-search');
    expect(mocks.selection()).toEqual(['quarterly']);
  });

  it('brings up the split already showing Search as it is', async () => {
    const { router, manager } = setup('/home/~/search');
    mocks.setSelection?.(['quarterly']);
    const [home, search] = manager.splits();
    manager.activateSplit(home!.id);

    const opened = navigateToSidebarView({
      viewId: 'search',
      shiftKey: false,
      openWithSplit: manager.openWithSplit,
    });
    await router.settled();

    expect(opened?.id).toBe(search!.id);
    expect(manager.activeSplitId()).toBe(search!.id);
    expect(router.panes()).toHaveLength(2);
    expect(routeId(router, 0)).toBe('view-home');
    expect(mocks.selection()).toEqual(['quarterly']);
  });

  it('opens another empty Search with Shift', async () => {
    const { router, manager } = setup('/home/~/search');
    mocks.setSelection?.(['quarterly']);
    manager.activateSplit(manager.splits()[0]!.id);

    navigateToSidebarView({
      viewId: 'search',
      shiftKey: true,
      openWithSplit: manager.openWithSplit,
    });
    await router.settled();

    expect(router.panes()).toHaveLength(3);
    expect(routeId(router, 2)).toBe('view-search');
    expect(mocks.selection()).toEqual([]);
  });
});
