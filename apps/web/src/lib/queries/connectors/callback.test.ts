import { queryClient } from '@queries/client';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type { Connector } from '@service-cognition/generated/schemas';
import { err, ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { confirmConnectorCallback } from './callback';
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
    completeConnectorConnect: vi.fn(),
    listConnectors: vi.fn(),
  },
}));

const client = vi.mocked(cognitionApiServiceClient);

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

let session = 0;
const nextSession = () => `sess_${++session}`;

beforeEach(() => {
  vi.clearAllMocks();
  queryClient.clear();
  client.listConnectors.mockResolvedValue(ok([]));
});

describe('confirming a hosted connect flow', () => {
  it('posts the session and code, and puts the connection in the list', async () => {
    client.completeConnectorConnect.mockResolvedValue(ok(linear('connected')));
    const callback = {
      key: 'app/linear',
      session: nextSession(),
      confirm: 'c',
    };
    expect(await confirmConnectorCallback(callback)).toBe('connected');
    expect(client.completeConnectorConnect).toHaveBeenCalledExactlyOnceWith({
      key: 'app/linear',
      account: undefined,
      session: callback.session,
      confirm: 'c',
    });
    expect(
      queryClient.getQueryData<Connector[]>(connectorListKey())
    ).toBeDefined();
  });

  it('uses a code at most once', async () => {
    client.completeConnectorConnect.mockResolvedValue(ok(linear('connected')));
    const callback = {
      key: 'app/linear',
      session: nextSession(),
      confirm: 'c',
    };
    await confirmConnectorCallback(callback);
    expect(await confirmConnectorCallback(callback)).toBe('failed');
    expect(client.completeConnectorConnect).toHaveBeenCalledOnce();
  });

  it('posts nothing for a flow that failed', async () => {
    expect(
      await confirmConnectorCallback({
        key: 'app/linear',
        session: nextSession(),
      })
    ).toBe('failed');
    expect(client.completeConnectorConnect).not.toHaveBeenCalled();
  });

  it("fails when the server refuses, as it does another user's flow", async () => {
    client.completeConnectorConnect.mockResolvedValue(
      err([{ code: 'NOT_FOUND', message: 'Resource not found' }])
    );
    expect(
      await confirmConnectorCallback({
        key: 'app/linear',
        session: nextSession(),
        confirm: 'c',
      })
    ).toBe('failed');
  });

  it('fails when the recorded connection is not usable', async () => {
    client.completeConnectorConnect.mockResolvedValue(
      ok(linear('needsReauth'))
    );
    expect(
      await confirmConnectorCallback({
        key: 'app/linear',
        session: nextSession(),
        confirm: 'c',
      })
    ).toBe('failed');
  });
});
