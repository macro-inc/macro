import 'fake-indexeddb/auto';
import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  SplitRouter,
  type SplitRoutes,
} from '@app/lib/split-router';
import { paneRoute } from '@app/routes/app-route';
import {
  agentsArchiveRoute,
  agentsRoute,
  agentsViewRoute,
  appRoute,
  routinesRoute,
} from '@app/routes/routes';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { createAppPanePolicy } from '@components/app/split-layout/split-router/app-pane-policy';
import { splitContentFromLocation } from '@components/app/split-layout/split-router/legacy-route';
import { cleanup, render, waitFor } from '@solidjs/testing-library';
import { createEffect, onCleanup, Suspense } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { AgentsRouteView as RouteView } from './route-views';

function AgentsRouteView() {
  const panel = {
    panelSize: {
      get width() {
        return state.width;
      },
    },
  } as SplitPanelContextType;
  return (
    <SplitPanelContext.Provider value={panel}>
      <RouteView />
    </SplitPanelContext.Provider>
  );
}

const state = vi.hoisted(() => ({
  routeId: 'agents',
  redirect: vi.fn(),
  touch: false,
  width: 390,
  workspace: vi.fn(),
  content: undefined as (() => { type: string; id: string }) | undefined,
  selected: vi.fn(),
  dm: vi.fn(),
  personified: { enabled: false, loading: false },
}));

vi.mock('@app/lib/split-router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/lib/split-router')>()),
  defineRoute: (route: unknown) => route,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    handle: {
      content: () =>
        state.content?.() ?? {
          type: 'component',
          id: state.routeId,
          params: { agentPage: 'connections' },
        },
    },
  }),
}));
vi.mock('@components/app/split-layout/view-restoration', () => ({
  useViewRestoration: () => {},
}));
vi.mock('@components/app/split-layout/split-router/app-route-shell', () => ({
  withAuth: (view: unknown) => view,
  usePageViewTracking: () => {},
  RedirectSplit: (props: { to: unknown; mergeHistory?: boolean }) => {
    state.redirect(props.to, props.mergeHistory);
    return null;
  },
}));
vi.mock('@app/lib/analytics/posthog', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/lib/analytics/posthog')>()),
  useFeatureFlag: () => () => state.personified,
}));
vi.mock('./agents-view-skeleton', () => ({ AgentsViewSkeleton: () => null }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => state.touch,
}));
vi.mock('./views/AgentsView', () => ({
  AgentsView: (props: {
    route?: { conversation: { id: string } };
    dmChannelId?: string;
  }) => {
    state.workspace(props.route);
    state.dm(props.dmChannelId);
    createEffect(() => state.selected(props.route?.conversation.id));
    return <div data-testid="conversation-list" />;
  },
}));

beforeEach(() => {
  vi.clearAllMocks();
  state.touch = false;
  state.width = 390;
  state.routeId = 'agents';
  state.content = undefined;
  state.personified = { enabled: false, loading: false };
});
afterEach(cleanup);

it('replaces the mobile conversation alias instead of trapping Back in a redirect', () => {
  state.touch = true;
  state.routeId = 'agents-session~agents~session-id';
  render(() => (
    <Suspense fallback={null}>
      <AgentsRouteView />
    </Suspense>
  ));
  expect(state.redirect).toHaveBeenCalledWith(
    { type: 'agent', id: 'session-id' },
    true
  );
});

it('keeps a wide touch conversation in the Agents workspace instead of redirecting to a split', async () => {
  state.touch = true;
  state.width = 1000;
  state.routeId = 'agents-session~agents~session-id';
  render(() => (
    <Suspense fallback={null}>
      <AgentsRouteView />
    </Suspense>
  ));
  await waitFor(() =>
    expect(state.workspace).toHaveBeenCalledWith(
      expect.objectContaining({
        conversation: { type: 'agent_session', id: 'session-id' },
      })
    )
  );
  expect(state.redirect).not.toHaveBeenCalled();
  expect(state.dm).not.toHaveBeenCalledWith('channel-1');
});

// Use the production route definitions and outlet so a missing mountKey really remounts the source owner.
it.each([false, true])(
  'keeps the conversation source and scroll position across workspace destinations (touch=%s)',
  async (touch) => {
    state.touch = touch;
    const history = createMemoryHistory('/agents');
    const definitions: SplitRoutes = {
      definitions: [
        {
          ...appRoute,
          children: [
            agentsViewRoute,
            agentsArchiveRoute,
            routinesRoute,
            agentsRoute,
          ].map((route) => ({ ...route, component: AgentsRouteView })),
        },
      ],
      defaultRoute: () => paneRoute({ id: 'view-agents', params: {} }),
    };
    render(() => {
      const router = createSplitRouter({
        routes: definitions,
        history,
        paneStore: createMemoryPaneStore(),
        policy: createAppPanePolicy({
          manager: () => undefined,
          toContent: splitContentFromLocation,
          defaultLocation: () => ({
            route: paneRoute({ id: 'view-agents', params: {} }),
          }),
          stacked: () => touch,
        }),
      });
      state.content = () =>
        splitContentFromLocation(router.entry(router.panes()[0]!)!.location);
      onCleanup(router.dispose);
      return (
        <SplitRouter.Root router={router}>
          <SplitRouter.Outlet />
        </SplitRouter.Root>
      );
    });
    const list = document.querySelector<HTMLElement>(
      '[data-testid="conversation-list"]'
    )!;
    list.scrollTop = 200;
    for (const path of ['/routines', '/agents/archive', '/agents']) {
      await history.navigate(path);
      expect(document.querySelector('[data-testid="conversation-list"]')).toBe(
        list
      );
      expect(list.scrollTop).toBe(200);
      expect(state.workspace).toHaveBeenCalledTimes(1);
      expect(state.selected.mock.calls.every(([id]) => id === undefined)).toBe(
        true
      );
      expect(state.redirect).not.toHaveBeenCalled();
    }
  }
);

it('shows an agent direct message beside the sidebar with the prototype on', () => {
  state.width = 1000;
  state.personified = { enabled: true, loading: false };
  state.routeId = 'agents-session~agent-dms~channel-1';
  render(() => (
    <Suspense fallback={null}>
      <AgentsRouteView />
    </Suspense>
  ));

  expect(state.dm).toHaveBeenCalledWith('channel-1');
  expect(state.redirect).not.toHaveBeenCalled();
});

it.each([
  ['the prototype is off', false, { enabled: false, loading: false }],
  ['the layout is a phone', true, { enabled: true, loading: false }],
])('opens the channel itself when %s', (_reason, phone, personified) => {
  state.touch = phone;
  state.width = phone ? 390 : 1000;
  state.personified = personified;
  state.routeId = 'agents-session~agent-dms~channel-1';
  render(() => (
    <Suspense fallback={null}>
      <AgentsRouteView />
    </Suspense>
  ));

  expect(state.redirect).toHaveBeenCalledWith(
    { type: 'channel', id: 'channel-1' },
    true
  );
});

it('waits for the flag before deciding where a direct message opens', () => {
  state.width = 1000;
  state.personified = { enabled: false, loading: true };
  state.routeId = 'agents-session~agent-dms~channel-1';
  render(() => (
    <Suspense fallback={null}>
      <AgentsRouteView />
    </Suspense>
  ));

  expect(state.redirect).not.toHaveBeenCalled();
});
