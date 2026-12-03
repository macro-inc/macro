import type { openPipedreamConnectUI } from '@core/pipedream/connect-ui';
import { authKeys } from '@queries/auth/keys';
import type { Connector } from '@service-cognition/generated/schemas';
import { hashKey } from '@tanstack/solid-query';
import { CombinedError } from '@urql/core';
import { err, ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { makeSubject, onEnd, pipe } from 'wonka';

const mocks = vi.hoisted(() => ({
  native: false,
  userId: 'user-one',
  start: vi.fn(),
  complete: vi.fn(),
  open: vi.fn(),
  openNative: vi.fn(),
  closeDialog: vi.fn(),
  closeTab: vi.fn(),
  reservePopup: vi.fn(),
  assignUrl: vi.fn(),
  setData: vi.fn(),
  fetchList: vi.fn(),
  invalidate: vi.fn(async () => {}),
  /** What happened, in order: streams opened and pages assigned. */
  order: [] as string[],
  streams: [] as { next: (value: unknown) => void }[],
  openStreams: 0,
  reconnectListeners: new Set<() => void>(),
  cacheListeners: new Set<(event: { query: { queryHash: string } }) => void>(),
}));
vi.mock('@core/util/platform', () => ({ isTauri: () => mocks.native }));
vi.mock('@core/pipedream/connect-native', () => ({
  openNativePipedreamConnectUI: mocks.openNative,
}));
vi.mock('@core/pipedream/connect-ui', () => ({
  openPipedreamConnectUI: mocks.open,
}));
vi.mock('@core/pipedream/oauth-popup', () => ({
  reserveOauthPopup: mocks.reservePopup,
  assignOauthUrl: mocks.assignUrl,
}));
vi.mock('@queries/client', () => ({
  queryClient: {
    setQueryData: mocks.setData,
    invalidateQueries: mocks.invalidate,
    fetchQuery: mocks.fetchList,
    getQueryData: () => ({ id: mocks.userId }),
    getQueryCache: () => ({
      subscribe: (
        listener: (event: { query: { queryHash: string } }) => void
      ) => {
        mocks.cacheListeners.add(listener);
        return () => mocks.cacheListeners.delete(listener);
      },
    }),
  },
}));
vi.mock('@service-cognition/client', () => ({
  cognitionApiServiceClient: {
    startConnectorConnect: mocks.start,
    completeConnectorConnect: mocks.complete,
  },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({
    subscription: () => {
      const stream = makeSubject<unknown>();
      mocks.streams.push(stream);
      mocks.order.push('subscribe');
      mocks.openStreams++;
      return pipe(
        stream.source,
        onEnd(() => mocks.openStreams--)
      );
    },
  }),
  subscribeGraphqlSoupReconnected: (listener: () => void) => {
    mocks.reconnectListeners.add(listener);
    return () => mocks.reconnectListeners.delete(listener);
  },
}));

import { connectConnector } from './connect';
import { connectorListKey } from './keys';

const NOT_FOUND = err([{ code: 'NOT_FOUND', message: 'Resource not found' }]);

function connectorRow(
  key: string,
  status: Connector['status'] = 'connected'
): Connector {
  return {
    key,
    target: { type: 'app', slug: key.slice('app/'.length) },
    name: 'Linear',
    status,
    connectable: true,
    mcp: true,
    api: true,
    importAvailable: false,
  };
}

function connector(key: string, status: Connector['status'] = 'connected') {
  return ok<Connector>(connectorRow(key, status));
}

const DIALOG = {
  type: 'embeddedDialog' as const,
  token: 'ctok_fixture',
  expiresAt: '2026-11-22T00:00:00Z',
  link: 'https://connect.example/connect?token=ctok_fixture&app=slack_v2',
};

type DialogOptions = Parameters<typeof openPipedreamConnectUI>[0];

/** Start connecting and wait for the embedded dialog to open. */
async function openDialog(key: string) {
  mocks.start.mockResolvedValue(ok(DIALOG));
  const opened = Promise.withResolvers<DialogOptions>();
  const open = mocks.native ? mocks.openNative : mocks.open;
  open.mockImplementation((options: DialogOptions) => {
    opened.resolve(options);
    return { close: mocks.closeDialog };
  });
  const pending = connectConnector({ key });
  return { pending, options: await opened.promise };
}

beforeEach(() => {
  vi.clearAllMocks();
  vi.useRealTimers();
  mocks.native = false;
  mocks.userId = 'user-one';
  mocks.order = [];
  mocks.streams = [];
  mocks.openStreams = 0;
  mocks.reconnectListeners.clear();
  mocks.cacheListeners.clear();
  mocks.complete.mockResolvedValue(NOT_FOUND);
  mocks.fetchList.mockResolvedValue([]);
  mocks.reservePopup.mockReturnValue({ closed: false, close: mocks.closeTab });
  mocks.assignUrl.mockImplementation(() => mocks.order.push('assign'));
});

describe('connecting through an embedded dialog', () => {
  it("opens the server's dialog for the app its link names, then records the connection", async () => {
    mocks.complete.mockResolvedValue(connector('app/slack'));
    const { pending, options } = await openDialog('app/slack');
    expect(mocks.start).toHaveBeenCalledWith({ key: 'app/slack' });
    expect(options).toMatchObject({ token: 'ctok_fixture', app: 'slack_v2' });
    // The tab reserved in the click is not needed for a dialog.
    expect(mocks.closeTab).toHaveBeenCalledOnce();
    expect(mocks.assignUrl).not.toHaveBeenCalled();
    options.onEvent({ type: 'success', accountId: 'apn_fixture' });
    expect(await pending).toBe('connected');
    expect(mocks.complete).toHaveBeenCalledWith({ key: 'app/slack' });
    expect(mocks.setData).toHaveBeenCalledOnce();
    expect(mocks.closeDialog).toHaveBeenCalled();
  });

  it('uses the system browser in the native apps', async () => {
    mocks.native = true;
    mocks.complete.mockResolvedValue(connector('app/linear'));
    const { pending, options } = await openDialog('app/linear');
    expect(mocks.open).not.toHaveBeenCalled();
    options.onEvent({ type: 'success', accountId: 'apn_fixture' });
    expect(await pending).toBe('connected');
  });

  it('asks the server once when the dialog closes without reporting success', async () => {
    const { pending, options } = await openDialog('app/linear');
    options.onEvent({ type: 'close' });
    expect(await pending).toBe('closed');
    expect(mocks.complete).toHaveBeenCalledOnce();
    expect(mocks.setData).not.toHaveBeenCalled();
  });

  it('records a connection the dialog made but never reported', async () => {
    mocks.complete.mockResolvedValue(connector('app/linear'));
    const { pending, options } = await openDialog('app/linear');
    options.onEvent({ type: 'close' });
    expect(await pending).toBe('connected');
  });

  it('keeps errors inside the dialog, where the user can retry', async () => {
    mocks.complete.mockResolvedValue(connector('app/linear'));
    const { pending, options } = await openDialog('app/linear');
    options.onEvent({ type: 'error', error: 'bad key' });
    expect(mocks.complete).not.toHaveBeenCalled();
    options.onEvent({ type: 'success', accountId: 'apn_fixture' });
    expect(await pending).toBe('connected');
  });

  it('does not record a connection after the user changes accounts', async () => {
    mocks.complete.mockResolvedValue(connector('app/linear'));
    const { pending, options } = await openDialog('app/linear');
    mocks.userId = 'user-two';
    options.onEvent({ type: 'success', accountId: 'apn_fixture' });
    expect(await pending).toBe('closed');
    expect(mocks.setData).not.toHaveBeenCalled();
  });

  it('fails when the recorded connection is not usable', async () => {
    mocks.complete.mockResolvedValue(connector('app/linear', 'notConnected'));
    const { pending, options } = await openDialog('app/linear');
    options.onEvent({ type: 'success', accountId: 'apn_fixture' });
    await expect(pending).rejects.toThrow();
  });
});

describe('connecting on a page', () => {
  it.each(['app/linear', 'server/aHR0cHM6Ly94'])(
    'reserves the tab inside the click for %s, before the server answers',
    (key) => {
      mocks.start.mockReturnValue(new Promise(() => {}));
      // The server never answers here: Safari only allows a tab opened in the
      // click, so it must already be open.
      expect(connectConnector({ key })).toBeInstanceOf(Promise);
      expect(mocks.reservePopup).toHaveBeenCalledOnce();
    }
  );

  it.each([
    ['app/linear', true],
    ['server/aHR0cHM6Ly94', false],
  ])(
    'links the tab to this one for %s only when Macro chose its page (%s)',
    (key, keepOpener) => {
      // Without it the browser refuses to retire a tab on the vendor's
      // origin; a server added by URL picks its own page, so it gets none.
      mocks.start.mockReturnValue(new Promise(() => {}));
      expect(connectConnector({ key })).toBeInstanceOf(Promise);
      expect(mocks.reservePopup).toHaveBeenCalledWith({ keepOpener });
    }
  );

  it.each(['app/linear', 'server/aHR0cHM6Ly94'])(
    'closes the reserved tab when the server refuses %s',
    async (key) => {
      mocks.start.mockResolvedValue(
        err([{ code: 'NOT_FOUND', message: 'Resource not found' }])
      );
      await expect(connectConnector({ key })).rejects.toThrow();
      expect(mocks.closeTab).toHaveBeenCalled();
      expect(mocks.assignUrl).not.toHaveBeenCalled();
    }
  );

  it('closes the reserved tab when another user signs in meanwhile', async () => {
    mocks.start.mockImplementation(async () => {
      mocks.userId = 'user-two';
      return ok({ type: 'openUrl', url: 'https://consent.example/linear' });
    });
    expect(await connectConnector({ key: 'app/linear' })).toBe('closed');
    expect(mocks.closeTab).toHaveBeenCalledOnce();
    expect(mocks.assignUrl).not.toHaveBeenCalled();
    expect(mocks.streams).toHaveLength(0);
  });
});

describe('hearing how a page connect finished', () => {
  const tab = { closed: false, close: vi.fn(), location: { href: '' } };
  const URL = 'https://consent.example/linear';

  beforeEach(() => {
    vi.useFakeTimers();
    tab.closed = false;
    tab.location.href = '';
    mocks.reservePopup.mockReturnValue(tab);
    mocks.start.mockResolvedValue(ok({ type: 'openUrl', url: URL }));
  });

  /** Start connecting and let the server's step open the page. */
  async function openPage(key = 'app/linear') {
    const pending = connectConnector({ key });
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.assignUrl).toHaveBeenCalledWith(tab, URL);
    return { pending };
  }

  const send = (
    connectorKey: string,
    outcome: 'CONNECTED' | 'FAILED' | 'REJECTED',
    stream = mocks.streams.length - 1
  ) =>
    mocks.streams[stream].next({
      data: {
        integrationConnectResults: { connectorKey, outcome, reason: null },
      },
    });

  /** Everything the wait set up is gone. */
  function expectCleanedUp() {
    expect(mocks.openStreams).toBe(0);
    expect(mocks.reconnectListeners.size).toBe(0);
    expect(mocks.cacheListeners.size).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  }

  it('listens for the result before the page opens', async () => {
    const { pending } = await openPage();
    expect(mocks.order).toEqual(['subscribe', 'assign']);
    send('app/linear', 'REJECTED');
    await pending;
  });

  it('is connected when the server says so, without asking it on a timer', async () => {
    mocks.fetchList.mockResolvedValue([connectorRow('app/linear')]);
    const { pending } = await openPage();
    // Well past the old 2s poll: nothing asks the server while waiting.
    await vi.advanceTimersByTimeAsync(60_000);
    expect(mocks.complete).not.toHaveBeenCalled();

    send('app/linear', 'CONNECTED');
    expect(await pending).toBe('connected');
    expect(mocks.complete).not.toHaveBeenCalled();
    // The list is read again, not the connection recorded again.
    expect(mocks.fetchList).toHaveBeenCalledOnce();
    expect(mocks.setData).toHaveBeenCalledOnce();
    // The result settled it; the tab, if still open, is only retired.
    expect(tab.location.href).toContain(
      '/pipedream/mcp/connect/callback?status=connected'
    );
    expect(tab.close).not.toHaveBeenCalled();
    expectCleanedUp();
  });

  it('fails when the reported connection is not usable', async () => {
    mocks.fetchList.mockResolvedValue([
      connectorRow('app/linear', 'notConnected'),
    ]);
    const { pending } = await openPage();
    send('app/linear', 'CONNECTED');
    await expect(pending).rejects.toThrow();
  });

  it('ends quietly when the user declines, and retires the tab', async () => {
    const { pending } = await openPage();
    send('app/linear', 'REJECTED');
    expect(await pending).toBe('closed');
    expect(tab.location.href).toContain(
      '/pipedream/mcp/connect/callback?status=error'
    );
    expect(mocks.complete).not.toHaveBeenCalled();
    expectCleanedUp();
  });

  it('fails when the connection fails', async () => {
    const { pending } = await openPage();
    send('app/linear', 'FAILED');
    await expect(pending).rejects.toThrow();
    expectCleanedUp();
  });

  it('asks the server once when another app reports connected', async () => {
    // An overlaid app can report under another key than the one started.
    const answer = Promise.withResolvers<unknown>();
    mocks.complete.mockReturnValue(answer.promise);
    const { pending } = await openPage();
    send('app/slack', 'REJECTED');
    expect(mocks.complete).not.toHaveBeenCalled();

    send('app/slack', 'CONNECTED');
    send('app/slack_v2', 'CONNECTED');
    expect(mocks.complete).toHaveBeenCalledOnce();
    expect(mocks.complete).toHaveBeenCalledWith({ key: 'app/linear' });

    answer.resolve(connector('app/linear'));
    expect(await pending).toBe('connected');
    expect(mocks.complete).toHaveBeenCalledOnce();
    expectCleanedUp();
  });

  it('keeps waiting when that check finds nothing', async () => {
    const { pending } = await openPage();
    send('app/slack', 'CONNECTED');
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.complete).toHaveBeenCalledOnce();

    send('app/linear', 'REJECTED');
    expect(await pending).toBe('closed');
  });

  it('asks the server a moment after the window comes back to the front', async () => {
    // The native apps return from the system browser this way.
    mocks.complete.mockResolvedValue(connector('app/linear'));
    const { pending } = await openPage();
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(2_999);
    expect(mocks.complete).not.toHaveBeenCalled();
    // A newer return to the front restarts the wait, still one check.
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(2_999);
    expect(mocks.complete).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(await pending).toBe('connected');
    expect(mocks.complete).toHaveBeenCalledOnce();
    expectCleanedUp();
  });

  it('lets a result pushed just after the window returns settle without asking', async () => {
    // A consent tab that closes itself hands focus back as its result comes.
    mocks.fetchList.mockResolvedValue([connectorRow('app/linear')]);
    const { pending } = await openPage();
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(1_000);
    send('app/linear', 'CONNECTED');
    expect(await pending).toBe('connected');
    await vi.advanceTimersByTimeAsync(10_000);
    expect(mocks.complete).not.toHaveBeenCalled();
    expectCleanedUp();
  });

  it('asks the server when the page becomes visible again', async () => {
    mocks.complete.mockResolvedValue(connector('app/linear'));
    const { pending } = await openPage();
    const visibility = vi
      .spyOn(document, 'visibilityState', 'get')
      .mockReturnValue('visible');
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.advanceTimersByTimeAsync(3_000);
    expect(await pending).toBe('connected');
    visibility.mockRestore();
  });

  it('stops when the consent tab was closed without connecting', async () => {
    const { pending } = await openPage();
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(3_000);
    // Still open: keep waiting.
    expect(mocks.complete).toHaveBeenCalledOnce();

    tab.closed = true;
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(3_000);
    expect(await pending).toBe('closed');
    // A closed tab is left alone.
    expect(tab.location.href).toBe('');
    expect(mocks.complete).toHaveBeenCalledTimes(2);
    expectCleanedUp();
  });

  it('asks the server when the socket reconnects', async () => {
    mocks.complete.mockResolvedValue(connector('app/linear'));
    const { pending } = await openPage();
    for (const listener of mocks.reconnectListeners) listener();
    expect(await pending).toBe('connected');
    expect(mocks.complete).toHaveBeenCalledOnce();
  });

  it('opens the stream again after it errors, then asks the server once', async () => {
    const { pending } = await openPage();
    mocks.streams[0].next({
      error: new CombinedError({ networkError: new Error('ended') }),
    });
    expect(mocks.openStreams).toBe(0);
    await vi.advanceTimersByTimeAsync(2_999);
    expect(mocks.streams).toHaveLength(1);
    expect(mocks.complete).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    expect(mocks.streams).toHaveLength(2);
    expect(mocks.complete).toHaveBeenCalledOnce();

    send('app/linear', 'REJECTED', 1);
    expect(await pending).toBe('closed');
    expectCleanedUp();
  });

  it('stops quietly at the deadline and retires a tab still open', async () => {
    const { pending } = await openPage();
    await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
    expect(await pending).toBe('closed');
    expect(mocks.complete).not.toHaveBeenCalled();
    expect(tab.location.href).toContain(
      '/pipedream/mcp/connect/callback?status=error'
    );
    expectCleanedUp();
    // Nothing is heard once it ends.
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(3_000);
    expect(mocks.complete).not.toHaveBeenCalled();
  });

  it('fails at the deadline when its last check failed', async () => {
    mocks.complete.mockResolvedValue(
      err([{ code: 'NETWORK_ERROR', message: 'Failed to fetch' }])
    );
    const { pending } = await openPage();
    window.dispatchEvent(new Event('focus'));
    const outcome = expect(pending).rejects.toThrow('Failed to fetch');
    await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
    await outcome;
  });

  it('stops when another user signs in', async () => {
    const { pending } = await openPage();
    mocks.userId = 'user-two';
    for (const listener of mocks.cacheListeners)
      listener({ query: { queryHash: hashKey(authKeys.userInfo.queryKey) } });
    expect(await pending).toBe('closed');
    expectCleanedUp();
  });

  it('cleans up when the page cannot be opened', async () => {
    mocks.assignUrl.mockImplementation(() => {
      throw new Error('blocked');
    });
    const pending = connectConnector({ key: 'app/linear' });
    await expect(pending).rejects.toThrow('blocked');
    expectCleanedUp();
  });

  it('settles a managed account connect on the server, not the stream', async () => {
    // The stream carries the viewer's own results: the managed account's
    // result goes to that account, so the viewer's same-key one is a hint.
    const pending = connectConnector({ key: 'app/linear', account: 'agent' });
    await vi.advanceTimersByTimeAsync(0);
    mocks.complete.mockResolvedValue(connector('app/linear'));
    send('app/linear', 'CONNECTED');
    expect(await pending).toBe('connected');
    expect(mocks.complete).toHaveBeenCalledWith({
      key: 'app/linear',
      account: 'agent',
    });
    expect(mocks.fetchList).not.toHaveBeenCalled();
    expect(mocks.setData).toHaveBeenCalledWith(
      connectorListKey('agent'),
      expect.any(Function)
    );
  });

  it("ignores the viewer's own failure under a managed connect's key", async () => {
    const pending = connectConnector({ key: 'app/linear', account: 'agent' });
    await vi.advanceTimersByTimeAsync(0);
    send('app/linear', 'FAILED');
    send('app/linear', 'REJECTED');
    expect(mocks.complete).not.toHaveBeenCalled();
    mocks.complete.mockResolvedValue(connector('app/linear'));
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(3000);
    expect(await pending).toBe('connected');
  });

  describe('when the browser refuses to navigate the tab', () => {
    // A server's tab has no opener, so once it is on another origin the
    // browser throws instead of navigating it.
    const refusing = {
      closed: false,
      location: {
        set href(_url: string) {
          throw new DOMException('not allowed', 'SecurityError');
        },
      },
    };
    const SERVER = 'server/aHR0cHM6Ly94';

    beforeEach(() => {
      mocks.reservePopup.mockReturnValue(refusing);
    });

    it('still connects on the result', async () => {
      mocks.fetchList.mockResolvedValue([connectorRow(SERVER)]);
      const pending = connectConnector({ key: SERVER });
      await vi.advanceTimersByTimeAsync(0);
      send(SERVER, 'CONNECTED');
      expect(await pending).toBe('connected');
      expect(mocks.setData).toHaveBeenCalled();
    });

    it('still ends quietly at the deadline', async () => {
      const pending = connectConnector({ key: SERVER });
      await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
      expect(await pending).toBe('closed');
    });
  });
});

describe('connecting GitHub', () => {
  it('asks the server like any app and opens the page it answers', async () => {
    // A flagged user's GitHub goes through Connect's consent page, and the
    // account link through the app's own page: the server picks.
    const tab = { closed: false, close: mocks.closeTab };
    mocks.reservePopup.mockReturnValue(tab);
    mocks.start.mockResolvedValue(
      ok({ type: 'openUrl', url: 'https://app.example/app/connect/github' })
    );
    const pending = connectConnector({ key: 'app/github' });
    await vi.waitFor(() =>
      expect(mocks.assignUrl).toHaveBeenCalledWith(
        tab,
        'https://app.example/app/connect/github'
      )
    );
    expect(mocks.start).toHaveBeenCalledWith({ key: 'app/github' });
    // The page reports the link through the server.
    mocks.fetchList.mockResolvedValue([connectorRow('app/github')]);
    mocks.streams[0].next({
      data: {
        integrationConnectResults: {
          connectorKey: 'app/github',
          outcome: 'CONNECTED',
          reason: null,
        },
      },
    });
    expect(await pending).toBe('connected');
  });
});
