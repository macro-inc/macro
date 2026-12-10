/**
 * @vitest-environment jsdom
 */

import { queryClient } from '@queries/client';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type {
  Connector,
  ConnectorStatus,
} from '@service-cognition/generated/schemas';
import { QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import type { JSX } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { type ConnectorsSource, useConnectors } from './connectors';
import {
  useRemoveConnectorMutation,
  useUpdateConnectorMutation,
} from './mutations';

const mocks = vi.hoisted(() => ({
  invalidateGithubLink: vi.fn(async () => {}),
  invalidateSoup: vi.fn(),
  toastSuccess: vi.fn(),
  toastAlert: vi.fn(),
}));

vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: mocks.toastSuccess, alert: mocks.toastAlert },
}));

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
  };
});
vi.mock('@queries/soup/normalized-cache', () => ({
  invalidateAllSoup: mocks.invalidateSoup,
}));
vi.mock('@queries/auth/github-link', () => ({
  invalidateGithubLinkStatus: mocks.invalidateGithubLink,
}));
vi.mock('@service-cognition/client', () => ({
  cognitionApiServiceClient: {
    listConnectors: vi.fn(),
    updateConnector: vi.fn(),
    removeConnector: vi.fn(),
  },
}));

const client = vi.mocked(cognitionApiServiceClient);

function connector(
  target: Connector['target'],
  status: ConnectorStatus
): Connector {
  return {
    key: target.type === 'app' ? `app/${target.slug}` : 'server/aHR0cHM6Ly94',
    target,
    name: target.type === 'app' ? target.slug : 'Server',
    status,
    connectable: true,
    mcp: true,
    api: false,
    importAvailable: false,
    temporarilyUnavailable: false,
    source: 'macro',
  };
}

const LIST = [
  connector({ type: 'app', slug: 'linear' }, 'connected'),
  connector({ type: 'app', slug: 'notion' }, 'disabled'),
  connector({ type: 'app', slug: 'slack' }, 'needsReauth'),
  connector({ type: 'app', slug: 'stripe' }, 'notConnected'),
  connector({ type: 'server', url: 'https://x' }, 'connected'),
];

let dispose: (() => void) | undefined;

function renderHook<T>(factory: () => T): T {
  let result!: T;
  dispose = render(
    () => (
      <QueryClientProvider client={queryClient}>
        {(() => {
          result = factory();
          return null as unknown as JSX.Element;
        })()}
      </QueryClientProvider>
    ),
    document.body
  );
  return result;
}

function renderConnectors() {
  return renderHook(() => ({
    connectors: useConnectors(),
    update: useUpdateConnectorMutation(),
    remove: useRemoveConnectorMutation(),
  }));
}

async function loaded(connectors: ConnectorsSource) {
  await vi.waitFor(() => expect(connectors.ready()).toBe(true));
}

beforeEach(() => {
  vi.clearAllMocks();
  client.listConnectors.mockResolvedValue(ok(LIST));
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  queryClient.clear();
});

describe('useConnectors', () => {
  it('is not ready, and lists nothing, until the server answers', async () => {
    let answer!: (
      value: Awaited<ReturnType<typeof client.listConnectors>>
    ) => void;
    client.listConnectors.mockReturnValue(
      new Promise((resolve) => {
        answer = resolve;
      })
    );
    const { connectors } = renderConnectors();
    expect(connectors.ready()).toBe(false);
    expect(connectors.list()).toEqual([]);
    answer(ok(LIST));
    await loaded(connectors);
    expect(connectors.list()).toEqual(LIST);
  });

  it('answers with the server status and decides nothing itself', async () => {
    const { connectors } = renderConnectors();
    await loaded(connectors);
    expect(connectors.appStatus('linear')).toBe('connected');
    expect(connectors.appStatus('notion')).toBe('disabled');
    expect(connectors.appStatus('slack')).toBe('needsReauth');
    expect(connectors.appStatus('stripe')).toBe('notConnected');
    // An app the user does not hold is not connected.
    expect(connectors.appStatus('figma')).toBe('notConnected');
    expect(connectors.app('linear')?.key).toBe('app/linear');
    expect(connectors.find('server/aHR0cHM6Ly94')?.name).toBe('Server');
    // Only apps the server says are connected; servers are not apps.
    expect([...connectors.connectedApps()]).toEqual(['linear']);
  });

  it('reports a failed read without inventing an empty answer', async () => {
    client.listConnectors.mockResolvedValue(
      err([{ code: 'HTTP_ERROR', message: 'down' }])
    );
    const { connectors } = renderConnectors();
    await vi.waitFor(() => expect(connectors.error()).toBe(true));
    expect(connectors.ready()).toBe(false);
  });

  it('switches a connection off at once and keeps it on when the server refuses', async () => {
    const { connectors, update } = renderConnectors();
    await loaded(connectors);
    let refuse!: () => void;
    client.updateConnector.mockReturnValue(
      new Promise((resolve) => {
        refuse = () => resolve(err([{ code: 'HTTP_ERROR', message: 'no' }]));
      })
    );
    update.mutate({ key: 'app/linear', enabled: false });
    await vi.waitFor(() =>
      expect(connectors.appStatus('linear')).toBe('disabled')
    );
    expect(client.updateConnector).toHaveBeenCalledWith({
      key: 'app/linear',
      enabled: false,
    });
    refuse();
    await vi.waitFor(() =>
      expect(connectors.appStatus('linear')).toBe('connected')
    );
  });

  it('removes a connection, and removing GitHub refreshes the account link', async () => {
    client.listConnectors.mockResolvedValue(
      ok([...LIST, connector({ type: 'app', slug: 'github' }, 'connected')])
    );
    client.removeConnector.mockResolvedValue(ok({ vendorRevoke: null }));
    const { connectors, remove } = renderConnectors();
    await loaded(connectors);
    client.listConnectors.mockResolvedValue(ok(LIST));
    remove.mutate({ key: 'app/github' });
    await vi.waitFor(() =>
      expect(connectors.appStatus('github')).toBe('notConnected')
    );
    expect(client.removeConnector).toHaveBeenCalledWith({ key: 'app/github' });
    await vi.waitFor(() =>
      expect(mocks.invalidateGithubLink).toHaveBeenCalledOnce()
    );
    expect(mocks.invalidateSoup).toHaveBeenCalledOnce();
  });
});

describe('removing a connection', () => {
  it.each([
    ['revoked', mocks.toastSuccess, 'Access revoked at linear.'],
    ['notRevocable', mocks.toastAlert, 'may still list access'],
    ['failed', mocks.toastAlert, 'didn’t confirm revoking access'],
  ] as const)(
    'says what the vendor did when it %s',
    async (vendorRevoke, shown, text) => {
      mocks.toastSuccess.mockClear();
      mocks.toastAlert.mockClear();
      client.listConnectors.mockResolvedValue(ok(LIST));
      client.removeConnector.mockResolvedValue(ok({ vendorRevoke }));
      const { connectors, remove } = renderConnectors();
      await loaded(connectors);
      remove.mutate({ key: 'app/linear' });
      await vi.waitFor(() => expect(shown).toHaveBeenCalledOnce());
      expect(String(shown.mock.calls[0]?.[0])).toContain(text);
    }
  );

  it('says nothing when the source cannot tell', async () => {
    mocks.toastSuccess.mockClear();
    mocks.toastAlert.mockClear();
    client.listConnectors.mockResolvedValue(ok(LIST));
    client.removeConnector.mockResolvedValue(ok({ vendorRevoke: null }));
    const { connectors, remove } = renderConnectors();
    await loaded(connectors);
    remove.mutate({ key: 'app/linear' });
    await vi.waitFor(() => expect(client.removeConnector).toHaveBeenCalled());
    expect(mocks.toastSuccess).not.toHaveBeenCalled();
    expect(mocks.toastAlert).not.toHaveBeenCalled();
  });
});

describe("a teammate's connectors", () => {
  const AGENT = 'macro|ada@example.com';
  const AGENT_LIST = [
    connector({ type: 'app', slug: 'github' }, 'connected'),
    connector({ type: 'server', url: 'https://x' }, 'connected'),
  ];

  function renderBoth() {
    return renderHook(() => ({
      own: useConnectors(),
      agent: useConnectors({ account: () => AGENT }),
      update: useUpdateConnectorMutation(),
      remove: useRemoveConnectorMutation(),
    }));
  }

  beforeEach(() => {
    client.listConnectors.mockImplementation(async (args) =>
      ok(args?.account === AGENT ? AGENT_LIST : LIST)
    );
  });

  it("are read from the teammate's routes and kept apart from the viewer's", async () => {
    const { own, agent } = renderBoth();
    await loaded(own);
    await loaded(agent);
    expect(client.listConnectors).toHaveBeenCalledWith({ account: AGENT });
    expect(own.list()).toEqual(LIST);
    expect(agent.list()).toEqual(AGENT_LIST);
  });

  it("change only the teammate's list, and its GitHub is not the viewer's link", async () => {
    const { own, agent, update, remove } = renderBoth();
    await loaded(own);
    await loaded(agent);
    // Held unanswered, so the refetch after it can't race the check.
    client.updateConnector.mockReturnValue(new Promise(() => {}));
    client.removeConnector.mockResolvedValue(ok({ vendorRevoke: null }));

    update.mutate({
      account: AGENT,
      key: 'server/aHR0cHM6Ly94',
      enabled: false,
    });
    await vi.waitFor(() =>
      expect(agent.find('server/aHR0cHM6Ly94')?.status).toBe('disabled')
    );
    expect(own.find('server/aHR0cHM6Ly94')?.status).toBe('connected');
    expect(client.updateConnector).toHaveBeenCalledWith({
      account: AGENT,
      key: 'server/aHR0cHM6Ly94',
      enabled: false,
    });

    remove.mutate({ account: AGENT, key: 'app/github' });
    await vi.waitFor(() =>
      expect(client.removeConnector).toHaveBeenCalledWith({
        account: AGENT,
        key: 'app/github',
      })
    );
    await vi.waitFor(() => expect(remove.isSuccess).toBe(true));
    expect(mocks.invalidateGithubLink).not.toHaveBeenCalled();
    expect(mocks.invalidateSoup).not.toHaveBeenCalled();
  });
});
