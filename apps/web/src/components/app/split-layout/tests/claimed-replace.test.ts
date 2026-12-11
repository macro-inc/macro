import { crmRecordContent } from '@app/features/crm/crm-hosted-content';
import { projectHostedContent } from '@app/features/projects/project-content';
import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  type Entry,
  type SplitRoutes,
} from '@app/lib/split-router';
import { paneRoute } from '@app/routes/app-route';
import {
  activityRoute,
  agentsViewRoute,
  appRoute,
  callsRoute,
  companiesRoute,
  crmRecordRoute,
  forYouRoute,
  homeSplitRoute,
  notFoundRoute,
  notificationsRoute,
  passwordsRoute,
  projectDetailRoute,
  tasksSplitRoute,
} from '@app/routes/routes';
import { navigateToSidebarView } from '@components/app/app-sidebar/sidebar';
import type { BlockOrchestrator } from '@core/orchestrator';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createSplitLayout, type SplitId } from '../layoutManager';
import { createAppPanePolicy } from '../split-router/app-pane-policy';
import {
  resolveContentLocation,
  splitContentFromLocation,
} from '../split-router/legacy-route';

vi.mock('../componentRegistry', () => ({
  resolveComponent: vi.fn((id: string, params: Record<string, string>) => ({
    type: 'mock-component',
    id,
    params,
  })),
}));

vi.mock('@core/constant/allBlocks', () => ({
  isBlockAlias: vi.fn(() => false),
  resolveBlockAlias: vi.fn((type: string) => type),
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

const routes: SplitRoutes = {
  definitions: [
    {
      ...appRoute,
      children: [
        homeSplitRoute,
        { ...tasksSplitRoute, children: [projectDetailRoute] },
        forYouRoute,
        notificationsRoute,
        passwordsRoute,
        activityRoute,
        agentsViewRoute,
        callsRoute,
        { ...companiesRoute, children: [crmRecordRoute] },
        notFoundRoute,
      ],
    },
  ],
  defaultRoute: () => paneRoute({ id: 'view-home', params: {} }),
};

function createMockOrchestrator(): BlockOrchestrator {
  return {
    isBlockMounted: vi.fn(() => false),
    createBlockInstance: vi.fn((_type, id) => ({
      node: { type: 'mock-node', id },
      detach: vi.fn(),
      dispose: vi.fn(),
    })),
  } as unknown as BlockOrchestrator;
}

let dispose: (() => void) | undefined;

function setup(url: string) {
  return setupWithRouter(url).manager;
}

function setupWithRouter(url: string) {
  return createRoot((disposeRoot) => {
    dispose = disposeRoot;
    let manager: ReturnType<typeof createSplitLayout> | undefined;
    const router = createSplitRouter({
      routes,
      history: createMemoryHistory(url),
      paneStore: createMemoryPaneStore<Entry>(),
      policy: createAppPanePolicy({
        manager: () => manager,
        toContent: splitContentFromLocation,
        defaultLocation: () => ({
          route: paneRoute({ id: 'view-home', params: {} }),
        }),
        stacked: () => false,
      }),
    });
    manager = createSplitLayout(createMockOrchestrator(), {
      router,
      toLocation: (content) => resolveContentLocation(router.routes, content),
      toContent: splitContentFromLocation,
    });
    return { manager, router };
  });
}

afterEach(() => {
  dispose?.();
  dispose = undefined;
});

describe('replacing a split with content another pane claims', () => {
  const projectId = '01a1899a-b629-7e50-8e65-079fca623856';

  it('leaves the claiming split active instead of the replaced one', async () => {
    const manager = setup(`/home/~/tasks/projects/${projectId}/overview`);
    const [home, project] = manager.splits();
    expect(home?.content).toMatchObject({ type: 'component', id: 'home' });
    expect(project?.content).toMatchObject({ type: 'component', id: 'tasks' });
    manager.activateSplit(home!.id);

    const result = manager.openWithSplit(
      projectHostedContent(projectId, 'overview'),
      { handle: manager.getSplit(home!.id), preferNewSplit: false }
    );

    expect(result.status).toBe('opened');
    await vi.waitFor(() => expect(manager.activeSplitId()).toBe(project!.id));
    expect(manager.splits().map((split) => split.content.id)).toEqual([
      'home',
      'tasks',
    ]);
  });
});

describe('opening a new split for content another pane claims', () => {
  const projectId = '01a1899a-b629-7e50-8e65-079fca623856';

  it('brings the claiming split forward instead of opening nothing', async () => {
    const manager = setup(`/home/~/tasks/projects/${projectId}/overview`);
    const [home, project] = manager.splits();
    manager.activateSplit(home!.id);

    manager.openWithSplit(projectHostedContent(projectId, 'overview'), {
      handle: manager.getSplit(home!.id),
      preferNewSplit: true,
    });

    await vi.waitFor(() => expect(manager.activeSplitId()).toBe(project!.id));
    expect(manager.splits().map((split) => split.content.id)).toEqual([
      'home',
      'tasks',
    ]);
  });
});

// Views whose route lets one split own them; the split header's view
// switcher swaps a split's view through `navigateToSidebarView`.
describe.each([
  { viewId: 'for-you', path: 'for-you', routeId: 'view-for-you' },
  {
    viewId: 'notifications',
    path: 'notifications',
    routeId: 'view-notifications',
  },
  { viewId: 'passwords', path: 'passwords', routeId: 'view-passwords' },
  { viewId: 'activity', path: 'activity', routeId: 'view-activity' },
  { viewId: 'agents', path: 'agents', routeId: 'view-agents' },
  { viewId: 'calls', path: 'calls', routeId: 'view-calls' },
  { viewId: 'companies', path: 'companies', routeId: 'view-companies' },
] as const)('switching a split to $viewId', ({ viewId, path, routeId }) => {
  const routeIds = (router: ReturnType<typeof setupWithRouter>['router']) =>
    router
      .panes()
      .map((pane) => router.entry(pane)?.location.route.matches.at(-1)?.id);

  const switchTo = (
    manager: ReturnType<typeof setupWithRouter>['manager'],
    splitId: SplitId
  ) =>
    navigateToSidebarView({
      viewId,
      shiftKey: false,
      openWithSplit: (content, options) =>
        manager.openWithSplit(content, {
          ...options,
          handle: manager.getSplit(splitId),
        }),
    });

  it('shows it in this split while another split shows it', async () => {
    const { manager, router } = setupWithRouter(`/home/~/${path}`);
    const [home] = manager.splits();
    manager.activateSplit(home!.id);

    switchTo(manager, home!.id);
    await router.settled();

    expect(routeIds(router)).toEqual([routeId, routeId]);
    expect(manager.activeSplitId()).toBe(home!.id);
  });

  it('shows it in this split while it is not the active split', async () => {
    const { manager, router } = setupWithRouter(`/home/~/home/~/${path}`);
    const [first, second] = manager.splits();
    manager.activateSplit(second!.id);

    switchTo(manager, first!.id);
    await router.settled();

    expect(routeIds(router)).toEqual([routeId, 'view-home', routeId]);
  });

  // The rail and Go To aim at no split; they keep reusing the open one.
  it('brings up the split showing it from the rail', async () => {
    const { manager, router } = setupWithRouter(`/home/~/${path}`);
    const [home, shown] = manager.splits();
    manager.activateSplit(home!.id);

    navigateToSidebarView({
      viewId,
      shiftKey: false,
      openWithSplit: manager.openWithSplit,
    });
    await router.settled();

    expect(routeIds(router)).toEqual(['view-home', routeId]);
    expect(manager.activeSplitId()).toBe(shown!.id);
  });

  it('keeps it in this split when this split already shows it', async () => {
    const { manager, router } = setupWithRouter(`/${path}`);
    const [split] = manager.splits();

    switchTo(manager, split!.id);
    await router.settled();

    expect(routeIds(router)).toEqual([routeId]);
  });

  it('shows it in this split when no split shows it', async () => {
    const { manager, router } = setupWithRouter('/home/~/home');
    const [first] = manager.splits();
    manager.activateSplit(first!.id);

    switchTo(manager, first!.id);
    await router.settled();

    expect(routeIds(router)).toEqual([routeId, 'view-home']);
  });
});

describe('replacing a split with a duplicate-allowed hosted entity', () => {
  const companyId = '01a1899a-b629-7e50-8e65-079fca623856';

  // Customers allows a second copy of itself, not of a record it shows.
  it('still brings up the split showing the record', async () => {
    const { manager, router } = setupWithRouter(
      `/home/~/companies/company/${companyId}`
    );
    const [home, record] = manager.splits();
    manager.activateSplit(home!.id);

    manager.openWithSplit(
      crmRecordContent({ type: 'company', id: companyId }),
      {
        handle: manager.getSplit(home!.id),
        preferNewSplit: false,
        allowDuplicate: true,
      }
    );
    await router.settled();

    expect(manager.activeSplitId()).toBe(record!.id);
    expect(
      router
        .panes()
        .map((pane) => router.entry(pane)?.location.route.matches.at(-1)?.id)
    ).toEqual(['view-home', 'companies-record']);
  });
});
