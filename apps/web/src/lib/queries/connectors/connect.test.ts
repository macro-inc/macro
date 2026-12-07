import { announceConnectResult } from '@core/connectors/connect-channel';
import { fakeConnectChannelHub } from '@core/connectors/fake-connect-channel';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type { Connector } from '@service-cognition/generated/schemas';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { type ConnectDeps, connectConnector } from './connect';
import { connectorListKey } from './keys';

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
  };
});
vi.mock('@service-cognition/client', () => ({
  cognitionApiServiceClient: {
    startConnectorConnect: vi.fn(),
    listConnectors: vi.fn(),
  },
}));

const client = vi.mocked(cognitionApiServiceClient);
const HOSTED = 'https://connector.example.com/connect/sess_1';

function linear(status: Connector['status']): Connector {
  return {
    key: 'app/linear',
    target: { type: 'app', slug: 'linear' },
    name: 'Linear',
    status,
    connectable: true,
    mcp: true,
    api: true,
    importAvailable: false,
    importConnectable: false,
  };
}

/** A tab reserved in the click, as far as the connect can see it. */
function fakeTab() {
  return { closed: false, close: vi.fn(), location: { href: 'about:blank' } };
}

/** A browser whose callback page can talk to the connect over `hub`. */
function browser(overrides: Partial<ConnectDeps> = {}) {
  const hub = fakeConnectChannelHub();
  const tab = fakeTab();
  const deps: ConnectDeps = {
    reserveTab: () => tab,
    native: () => false,
    openExternal: vi.fn(),
    navigate: vi.fn(),
    channel: () => hub.open(),
    ...overrides,
  };
  /** The callback page announcing its result, as it does once confirmed. */
  const callbackPage = async (
    outcome: 'connected' | 'failed',
    key = 'app/linear'
  ) =>
    await announceConnectResult(
      { key, outcome },
      { ackWithinMs: 1000, channel: hub.open() }
    );
  return { deps, tab, hub, callbackPage };
}

function signIn(id: string) {
  queryClient.setQueryData(authKeys.userInfo.queryKey, { id });
}

beforeEach(() => {
  vi.clearAllMocks();
  queryClient.clear();
  signIn('macro|one@example.com');
  client.startConnectorConnect.mockResolvedValue(
    ok({ type: 'openUrl', url: HOSTED })
  );
  client.listConnectors.mockResolvedValue(ok([linear('notConnected')]));
});

afterEach(() => {
  vi.useRealTimers();
});

describe('connecting on the hosted page', () => {
  it('opens it in the reserved tab and ends connected when the callback page says so', async () => {
    const { deps, tab, callbackPage } = browser();
    const pending = connectConnector({ key: 'app/linear' }, deps);
    await vi.waitFor(() => expect(tab.location.href).toBe(HOSTED));
    client.listConnectors.mockResolvedValue(ok([linear('connected')]));
    expect(await callbackPage('connected')).toBeDefined();
    expect(await pending).toBe('connected');
    expect(queryClient.getQueryData<Connector[]>(connectorListKey())).toEqual([
      linear('connected'),
    ]);
  });

  it('asks the server for what the connection is for', async () => {
    const { deps, tab, callbackPage } = browser();
    const pending = connectConnector(
      { key: 'app/linear', surface: 'import' },
      deps
    );
    await vi.waitFor(() => expect(tab.location.href).toBe(HOSTED));
    expect(client.startConnectorConnect).toHaveBeenCalledWith({
      key: 'app/linear',
      account: undefined,
      surface: 'import',
    });
    client.listConnectors.mockResolvedValue(ok([linear('connected')]));
    await callbackPage('connected');
    expect(await pending).toBe('connected');
  });

  it('fails when the callback page reports a failed flow', async () => {
    const { deps, tab, callbackPage } = browser();
    const pending = connectConnector({ key: 'app/linear' }, deps);
    const failed = expect(pending).rejects.toThrow();
    await vi.waitFor(() => expect(tab.location.href).toBe(HOSTED));
    await callbackPage('failed');
    await failed;
  });

  it("waits through another connector's result", async () => {
    vi.useFakeTimers();
    const { deps, tab, callbackPage } = browser();
    const pending = connectConnector({ key: 'app/linear' }, deps);
    await vi.waitFor(() => expect(tab.location.href).toBe(HOSTED));
    const unanswered = callbackPage('connected', 'app/notion');
    await vi.advanceTimersByTimeAsync(1000);
    expect(await unanswered).toBeUndefined();
    client.listConnectors.mockResolvedValue(ok([linear('connected')]));
    const answered = callbackPage('connected');
    expect(await answered).toBeDefined();
    expect(await pending).toBe('connected');
  });

  it('ends closed when the user closes the tab without connecting', async () => {
    vi.useFakeTimers();
    const { deps, tab } = browser();
    const pending = connectConnector({ key: 'app/linear' }, deps);
    await vi.waitFor(() => expect(tab.location.href).toBe(HOSTED));
    tab.closed = true;
    await vi.advanceTimersByTimeAsync(4000);
    expect(await pending).toBe('closed');
  });

  it('finds a connection whose result never arrived once the tab closes', async () => {
    vi.useFakeTimers();
    const { deps, tab } = browser();
    const pending = connectConnector({ key: 'app/linear' }, deps);
    await vi.waitFor(() => expect(tab.location.href).toBe(HOSTED));
    client.listConnectors.mockResolvedValue(ok([linear('connected')]));
    tab.closed = true;
    await vi.advanceTimersByTimeAsync(4000);
    expect(await pending).toBe('connected');
  });

  it('ends closed at the session lifetime, and when another user signs in', async () => {
    vi.useFakeTimers();
    const first = browser();
    const timedOut = connectConnector({ key: 'app/linear' }, first.deps);
    await vi.advanceTimersByTimeAsync(10 * 60 * 1000 + 1000);
    expect(await timedOut).toBe('closed');

    const second = browser();
    const switched = connectConnector({ key: 'app/linear' }, second.deps);
    await vi.waitFor(() => expect(second.tab.location.href).toBe(HOSTED));
    signIn('macro|two@example.com');
    await vi.advanceTimersByTimeAsync(1000);
    expect(await switched).toBe('closed');
    // Nobody is left listening for a result.
    expect(second.hub.listening()).toBe(0);
  });

  it('closes the reserved tab when the server refuses', async () => {
    client.startConnectorConnect.mockResolvedValue(
      err([{ code: 'NOT_FOUND', message: 'Resource not found' }])
    );
    const { deps, tab } = browser();
    await expect(
      connectConnector({ key: 'app/linear' }, deps)
    ).rejects.toThrow();
    expect(tab.close).toHaveBeenCalled();
    expect(tab.location.href).toBe('about:blank');
  });
});

describe('connecting without a reserved tab', () => {
  it('goes to the hosted page in this tab when the popup was blocked', async () => {
    const { deps } = browser({ reserveTab: () => null });
    expect(await connectConnector({ key: 'app/linear' }, deps)).toBe('closed');
    expect(deps.navigate).toHaveBeenCalledExactlyOnceWith(HOSTED);
    expect(deps.openExternal).not.toHaveBeenCalled();
  });

  it('opens the system browser in the native apps, and finds the connection on return', async () => {
    const { deps } = browser({ reserveTab: () => null, native: () => true });
    const pending = connectConnector({ key: 'app/linear' }, deps);
    await vi.waitFor(() =>
      expect(deps.openExternal).toHaveBeenCalledExactlyOnceWith(HOSTED)
    );
    expect(deps.navigate).not.toHaveBeenCalled();
    client.listConnectors.mockResolvedValue(ok([linear('connected')]));
    window.dispatchEvent(new Event('focus'));
    expect(await pending).toBe('connected');
  });

  it('keeps waiting on return while a connection held before is unchanged', async () => {
    vi.useFakeTimers();
    queryClient.setQueryData(connectorListKey(), [linear('connected')]);
    client.listConnectors.mockResolvedValue(ok([linear('connected')]));
    const { deps, callbackPage } = browser({
      reserveTab: () => null,
      native: () => true,
    });
    const pending = connectConnector({ key: 'app/linear' }, deps);
    await vi.waitFor(() => expect(deps.openExternal).toHaveBeenCalled());
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(1000);
    expect(await Promise.race([pending, Promise.resolve('waiting')])).toBe(
      'waiting'
    );
    await callbackPage('connected');
    expect(await pending).toBe('connected');
  });
});
