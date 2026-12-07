import { CALENDAR_PREFERENCES_KEY } from '@app/features/calendar/calendar-preferences';
import { projectCommentUrl } from '@app/features/projects/project-content';
import {
  createMemoryPaneStore,
  createRoutesManifest,
  createSolidRouterHistory,
  createSplitRouter,
  decodePane,
  parseLocation,
  type SplitLocation,
  type SplitRoutes,
} from '@app/lib/split-router';
import { createFakeSolidRouter } from '@app/lib/split-router/tests/fake-solid-router';
import { createTestPolicy } from '@app/lib/split-router/tests/fixtures';
import {
  appRoute,
  baseRoute,
  calendarSearchRoute,
  calendarSettingsRoute,
  calendarSplitRoute,
  driveFolderDocumentRoute,
  driveFolderRoute,
  driveRootDocumentRoute,
  driveSplitRoute,
  driveTabDocumentRoute,
  driveTabRoute,
  homeCalendarRoute,
  homeSplitRoute,
  legacyContentRoute,
  notFoundRoute,
  notificationsRoute,
  projectDetailRoute,
  tasksSplitRoute,
} from '@app/routes/routes';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createAppSplitRouterMiddleware } from './app-middleware';
import {
  resolveContentLocation,
  splitContentFromLocation,
  splitLocationFromContent,
  upgradeLegacyPath,
} from './legacy-route';
import { createMacroMentionLinkResolver } from './mention-links';

vi.mock('@components/app/split-layout/componentRegistry', () => ({
  resolveComponent: vi.fn(() => ({ type: 'mock-component' })),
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

const definitions = {
  definitions: [
    baseRoute,
    {
      ...appRoute,
      children: [
        { ...homeSplitRoute, children: [homeCalendarRoute] },
        calendarSplitRoute,
        calendarSearchRoute,
        calendarSettingsRoute,
        {
          ...driveSplitRoute,
          children: [
            driveRootDocumentRoute,
            { ...driveFolderRoute, children: [driveFolderDocumentRoute] },
            { ...driveTabRoute, children: [driveTabDocumentRoute] },
          ],
        },
        { ...tasksSplitRoute, children: [projectDetailRoute] },
        legacyContentRoute,
        notificationsRoute,
        notFoundRoute,
      ],
    },
  ],
  defaultRoute: () => ({ matches: [{ id: baseRoute.id, params: {} }] }),
} satisfies SplitRoutes;
const routes = createRoutesManifest(definitions);

let cleanup: (() => void) | undefined;

function openApp(url: string, touch = false) {
  const solid = createFakeSolidRouter(url);
  return createRoot((dispose) => {
    const router = createSplitRouter({
      routes: definitions,
      history: (manifest) =>
        createSolidRouterHistory({
          location: solid.location,
          navigate: solid.navigate,
          base: '/app',
          transformPath: (path) => upgradeLegacyPath(manifest, path),
        }),
      paneStore: createMemoryPaneStore(),
      policy: createTestPolicy().policy,
      middleware: createAppSplitRouterMiddleware({
        isTouchDevice: () => touch,
      }),
    });
    cleanup = () => {
      router.dispose();
      dispose();
    };
    return { solid, router };
  });
}

afterEach(() => {
  cleanup?.();
  cleanup = undefined;
  localStorage.clear();
  vi.useRealTimers();
});

describe('upgradeLegacyPath', () => {
  it('sends the retired Getting Started path to Home', () => {
    expect(upgradeLegacyPath(routes, '/getting-started')).toBe('/home');
  });

  it('sends the retired New Home path to Notifications', () => {
    expect(upgradeLegacyPath(routes, '/new-home')).toBe('/notifications');
  });

  it('leaves a path named like an object property to Not Found', () => {
    expect(upgradeLegacyPath(routes, '/constructor')).toBe('/constructor');
  });
});

describe('legacy link mentions', () => {
  const resolveMention = createMacroMentionLinkResolver(routes);
  const projectId = '01a15f1b-5b91-7aa3-885d-7d31fcc5a776';
  const commentId = '01a15f1b-5b91-7aa3-885d-7d31fcc5a778';
  const appUrl = (path: string) => `${window.location.origin}/app${path}`;

  it.each([
    `/component/initiative-view~${projectId}~overview?referral_code=abc`,
    `/component/initiative-view~${projectId}~tasks`,
    `/home/~/component/initiative-view~${projectId}~overview`,
  ])('pastes a shared project link %s as a project mention', (path) => {
    expect(resolveMention(appUrl(path))).toEqual({
      id: projectId,
      block: 'initiative',
      params: {},
    });
  });

  it.each([
    `/tasks/projects/${projectId}/overview?s0.tasks.tab=projects`,
    `/tasks/projects/${projectId}/tasks`,
  ])('pastes a project link %s as a project mention', (path) => {
    expect(resolveMention(appUrl(path))).toEqual({
      id: projectId,
      block: 'initiative',
      params: {},
    });
  });

  it.each([
    `/component/initiative-view~${projectId}~overview~${commentId}`,
    `/tasks/projects/${projectId}/overview?s0.project.discussionId=${commentId}&s0.tasks.tab=projects`,
    `/home/~/tasks/projects/${projectId}/overview?s1.project.discussionId=${commentId}`,
  ])('keeps the comment a project comment link %s names', (path) => {
    expect(resolveMention(appUrl(path))).toEqual({
      id: projectId,
      block: 'initiative',
      params: { comment_id: commentId },
    });
  });

  it('keeps only the comment of the pane a link pastes', () => {
    const otherComment = '01a15f1b-5b91-7aa3-885d-7d31fcc5a779';
    expect(
      resolveMention(
        appUrl(
          `/tasks/projects/${otherComment}/overview/~/tasks/projects/${projectId}/overview?s0.project.discussionId=${otherComment}`
        )
      )
    ).toEqual({ id: projectId, block: 'initiative', params: {} });
  });

  it.each(['task', 'md'])(
    'keeps the comment a %s comment link names',
    (type) => {
      const documentId = '01a15f1b-5b91-7aa3-885d-7d31fcc5a777';
      expect(
        resolveMention(appUrl(`/${type}/${documentId}?comment_id=comment-1`))
      ).toEqual({
        id: documentId,
        block: type,
        params: { comment_id: 'comment-1' },
      });
    }
  );

  it('keeps the table and view of a database link opened in the app', () => {
    const databaseId = '01a1d6aa-3b54-72fc-8a19-2f097c4ba71e';
    expect(
      resolveMention(
        appUrl(`/database/${databaseId}?tableId=table-1&viewId=view-1`)
      )
    ).toEqual({
      id: databaseId,
      block: 'database',
      params: { tableId: 'table-1', viewId: 'view-1' },
    });
  });

  it('keeps the row of a database row link opened in the app', () => {
    const databaseId = '01a1d6aa-3b54-72fc-8a19-2f097c4ba71e';
    expect(
      resolveMention(
        appUrl(`/database/${databaseId}?tableId=table-1&rowId=row-1`)
      )
    ).toEqual({
      id: databaseId,
      block: 'database',
      params: { tableId: 'table-1', rowId: 'row-1' },
    });
  });

  function redirectOf(location: SplitLocation) {
    const middleware = createAppSplitRouterMiddleware({
      isTouchDevice: () => false,
    });
    const results = middleware.map((handler) => {
      const result = handler({
        routes,
        from: undefined,
        to: { id: 'entry', location },
        path: '',
        cause: 'navigate',
        signal: new AbortController().signal,
        redirect: (path) => ({ type: 'redirect', to: path }),
        cancel: () => ({ type: 'cancel' }),
      });
      if (result instanceof Promise) throw new Error('Unexpected async');
      return result;
    });
    const redirect = results.find((result) => result !== undefined);
    if (redirect?.type !== 'redirect') throw new Error('Expected a redirect');
    return new URL(redirect.to, window.location.origin);
  }

  it('opens a shared project link in Tasks', () => {
    const url = redirectOf({
      route: decodePane(routes, ['initiative', projectId])!,
    });
    expect(url.pathname).toBe(`/tasks/projects/${projectId}/overview`);
  });

  it('opens a project mention at the comment it names in Tasks', () => {
    const url = redirectOf(
      resolveContentLocation(routes, {
        type: 'initiative',
        id: projectId,
        params: { comment_id: commentId },
      })
    );
    expect(url.pathname).toBe(`/tasks/projects/${projectId}/overview`);
    expect(Object.fromEntries(url.searchParams)).toEqual({
      's0.project.discussionId': commentId,
      's0.tasks.tab': 'projects',
    });
  });

  it('pastes the link a project comment mention copies as that mention', () => {
    expect(resolveMention(projectCommentUrl(projectId, commentId))).toEqual({
      id: projectId,
      block: 'initiative',
      params: { comment_id: commentId },
    });
  });

  it('pastes a project link naming no message as the project', () => {
    expect(
      resolveMention(
        appUrl(
          `/tasks/projects/${projectId}/overview?s0.project.discussionId=not-a-message`
        )
      )
    ).toEqual({ id: projectId, block: 'initiative', params: {} });
  });

  it('pastes a legacy block pane as a mention of its block', () => {
    expect(resolveMention(appUrl(`/home/~/md/${projectId}`))).toEqual({
      id: projectId,
      block: 'md',
      params: {},
    });
  });

  it.each([
    '/component/initiative-view~not-a-uuid~overview',
    '/component/settings',
    '/md/not-a-uuid',
  ])('leaves %s as a link', (path) => {
    expect(resolveMention(appUrl(path))).toBeUndefined();
  });
});

describe('opening an app URL', () => {
  it.each([calendarSettingsRoute, calendarSearchRoute])(
    'keeps $id as a native view and returns to the calendar on Back',
    async (destination) => {
      vi.useFakeTimers();
      const { solid, router } = openApp('/app/calendar/month', true);
      await router.settled();
      const pane = router.panes()[0]!;

      await router.navigatePane(pane, { route: destination });
      vi.runAllTimers();
      const settings = router.entry(pane)!;
      // The split panel resolves every committed route through this adapter.
      // An unrecognized settings route throws and makes the panel restore Calendar.
      expect(splitContentFromLocation(settings.location)).toEqual({
        type: 'component',
        id:
          destination === calendarSearchRoute
            ? 'calendar-search'
            : 'calendar-settings',
      });
      expect(solid.landed()).toBe(`/app/${destination.path}`);
      expect(
        resolveContentLocation(
          routes,
          splitContentFromLocation(settings.location)
        )
      ).toEqual(settings.location);

      await router.navigatePane(pane, -1);
      vi.runAllTimers();
      expect(solid.landed()).toBe('/app/calendar/month');
      expect(router.entry(pane)?.location.route.matches.at(-1)?.id).toBe(
        calendarSplitRoute.id
      );
    }
  );

  it.each([calendarSettingsRoute, calendarSearchRoute])(
    'opens the $id deep link without treating it as a period',
    async (destination) => {
      const { solid, router } = openApp(`/app/${destination.path}`, true);
      await router.settled();
      const entry = router.entry(router.panes()[0]!)!;
      expect(entry.location.route.matches.at(-1)?.id).toBe(destination.id);
      expect(splitContentFromLocation(entry.location)).toEqual({
        type: 'component',
        id:
          destination === calendarSearchRoute
            ? 'calendar-search'
            : 'calendar-settings',
      });
      expect(solid.landed()).toBe(`/app/${destination.path}`);
    }
  );
  it.each([
    '/app/task/task-1?comment_id=comment-1',
    '/app/md/document-1?comment_id=comment-1',
    '/app/md/document-1?node_id=node-1',
  ])('keeps the place a document link names on touch: %s', async (url) => {
    vi.useFakeTimers();
    const { solid, router } = openApp(url, true);
    await router.settled();
    vi.runAllTimers();

    expect(solid.landed()).toBe(url);
  });
  it.each([
    '/drive/md/document',
    '/drive/recent/pdf/document',
    '/drive/folder/folder/md/document',
  ])('keeps the touch Drive preview in its workspace: %s', async (path) => {
    vi.useFakeTimers();
    const { router, solid } = openApp('/app/drive', true);
    await router.settled();
    const pane = router.panes()[0]!;

    await router.navigatePane(pane, path, {
      state: [{ type: 'document', id: 'document' }],
    });
    vi.runAllTimers();

    expect(solid.landed()).toBe(`/app${path}`);
    expect(router.panes()).toEqual([pane]);
    expect(router.entry(pane)?.state).toEqual([
      { type: 'document', id: 'document' },
    ]);
    expect(
      router
        .entry(pane)
        ?.location.route.matches.some((match) => match.id === 'drive')
    ).toBe(true);
  });

  it('opens a bare Calendar path at the preferred period with its event', async () => {
    vi.useFakeTimers();
    localStorage.setItem(
      CALENDAR_PREFERENCES_KEY,
      JSON.stringify({ periodView: 'dayGridMonth' })
    );
    const { solid, router } = openApp('/app/calendar?eventId=event-1');
    await router.settled();
    vi.runAllTimers();

    expect(parseLocation(solid.landed()).path).toBe('/app/calendar/month');
    const entry = router.entry(router.panes()[0]!);
    expect(entry?.location.route.matches.at(-1)).toEqual({
      id: calendarSplitRoute.id,
      params: { period: 'dayGridMonth' },
    });
    expect(entry?.location.search).toEqual({
      calendar: { eventId: ['event-1'] },
    });
  });

  it('opens a database link on the table and view it names', async () => {
    const { router } = openApp(
      '/app/database/database-1?tableId=table-1&viewId=view-1'
    );
    await router.settled();

    const entry = router.entry(router.panes()[0]!);
    expect(entry?.location.route.matches.at(-1)).toEqual({
      id: legacyContentRoute.id,
      params: { type: 'database', id: 'database-1' },
    });
    expect(entry?.location.search).toEqual({
      'database-detail': { tableId: ['table-1'], viewId: ['view-1'] },
    });
  });

  it('opens a database row link at the row it names', async () => {
    const { router } = openApp(
      '/app/database/database-1?tableId=table-1&rowId=row-1'
    );
    await router.settled();

    const entry = router.entry(router.panes()[0]!);
    expect(entry?.location.search).toEqual({
      'database-detail': { tableId: ['table-1'], rowId: ['row-1'] },
    });
  });

  it.each(['/app/calendar/week', '/app/home/calendar/day'])(
    'keeps %s',
    async (url) => {
      vi.useFakeTimers();
      const { solid, router } = openApp(url);
      await router.settled();
      vi.runAllTimers();

      expect(solid.landed()).toBe(url);
    }
  );
});

describe('an agent direct message beside the Agents sidebar', () => {
  it('round trips between its workspace content and its own route', () => {
    const content = {
      type: 'component' as const,
      id: 'agents-session~agent-dms~channel-1',
    };
    const location = splitLocationFromContent(routes, content);

    expect(location.route.matches.at(-1)).toMatchObject({
      id: 'agent-dms',
      params: { id: 'channel-1' },
    });
    expect(splitContentFromLocation(location)).toEqual(content);
  });
});

describe('resolveContentLocation', () => {
  it.each(['company', 'contact'] as const)(
    'keeps the Discussion message a %s opens at',
    (type) => {
      const location = resolveContentLocation(routes, {
        type,
        id: 'record',
        params: { comment_id: 'message' },
      });
      expect(location.search).toEqual({
        'crm-record': { commentId: ['message'], seek: [expect.any(String)] },
      });
    }
  );

  it('keeps the Discussion message a project opens at', () => {
    const location = resolveContentLocation(routes, {
      type: 'initiative',
      id: '01a15f1b-5b91-7aa3-885d-7d31fcc5a776',
      params: { comment_id: 'message' },
    });
    expect(location.search).toEqual({ project: { discussionId: ['message'] } });
  });

  it('adds no message to a record opened without one', () => {
    expect(
      resolveContentLocation(routes, { type: 'company', id: 'record' }).search
    ).toBeUndefined();
  });
});
