import { withResultMetadata } from '@graphql-cache/exchange/cache-result-metadata';
import { INITIAL_CACHE_REVISION } from '@graphql-cache/protocol';
import { WebsocketEvent } from '@macro-inc/collaboration/websocket';
import { createClient, type Operation } from '@urql/core';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { delay, map, pipe, tap } from 'wonka';
import { refreshEmailLabels, useEmailUserLabelsQuery } from './labels';

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => client,
}));

const reconnects = vi.hoisted(() => new Set<() => void>());
vi.mock('@service-connection/websocket', async () => ({
  ws: {
    addEventListener: (event: WebsocketEvent, callback: () => void) => {
      if (event === WebsocketEvent.Reconnect) reconnects.add(callback);
    },
  },
}));

/** The server's catalog, and how many of its next answers the cache cannot
 * store. */
const server = { names: ['Clients'], unstored: 0, fails: false };
const reads: Operation[] = [];
const client = createClient({
  url: '/graphql',
  exchanges: [
    () => (operations) =>
      pipe(
        operations,
        tap((operation: Operation) => {
          if (operation.kind === 'query') reads.push(operation);
          if (server.fails) throw new Error('offline');
        }),
        map((operation: Operation) =>
          withResultMetadata(
            {
              operation,
              data: {
                user: {
                  id: 'viewer',
                  emailLabels: server.names.map((name, index) => ({
                    id: `label-${index}`,
                    linkId: 'inbox',
                    providerLabelId: `Label_${index}`,
                    name,
                    createdAt: '2026-12-11T00:00:00Z',
                    type: 'user',
                    messageListVisibility: 'show',
                    labelListVisibility: 'label_show',
                  })),
                },
              },
              stale: false,
              hasNext: false,
            },
            {
              source: 'live-network',
              persistence: Promise.resolve(
                operation.kind === 'query' && server.unstored-- > 0
                  ? undefined
                  : INITIAL_CACHE_REVISION
              ),
            }
          )
        ),
        delay(1)
      ),
  ],
});

const disposers: Array<() => void> = [];

async function open(enabled: () => boolean = () => true) {
  let reader!: ReturnType<typeof useEmailUserLabelsQuery>;
  let dispose!: () => void;
  createRoot((disposeRoot) => {
    dispose = disposeRoot;
    reader = useEmailUserLabelsQuery(enabled);
  });
  disposers.push(dispose);
  await vi.waitFor(() => expect(reader.isFetched).toBe(true));
  return { reader, close: dispose };
}

async function mount(enabled?: () => boolean) {
  const { reader } = await open(enabled);
  await vi.waitFor(() => expect(reader.isSuccess).toBe(true));
  reads.length = 0;
  return reader;
}

const names = (reader: ReturnType<typeof useEmailUserLabelsQuery>) =>
  reader.data?.labels.map((label) => label.name);

beforeEach(async () => {
  server.names = ['Clients'];
  server.unstored = 0;
  server.fails = false;
  // With no reader mounted this only marks the last answer stale.
  await refreshEmailLabels();
  reads.length = 0;
});

afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
});

describe('useEmailUserLabelsQuery', () => {
  // When this fails, a label renamed or added in the mailbox shows in an open
  // tab only after a reload.
  it('shows a label renamed in the mailbox once the catalog is read again', async () => {
    const reader = await mount();
    expect(names(reader)).toEqual(['Clients']);

    server.names = ['Customers', 'Travel'];
    await refreshEmailLabels();

    await vi.waitFor(() =>
      expect(names(reader)).toEqual(['Customers', 'Travel'])
    );
    expect(reads).toHaveLength(1);
    expect(reads[0]?.context.requestPolicy).toBe('network-only');
  });

  it('offers retry while the cache could not store the catalog, which label writes project through', async () => {
    server.unstored = 2;
    const { reader } = await open();
    await vi.waitFor(() => expect(reader.isError).toBe(true));
    expect(reader.data).toBeUndefined();
    expect(reads).toHaveLength(2);

    await reader.refetch();

    await vi.waitFor(() => expect(reader.isError).toBe(false));
    expect(names(reader)).toEqual(['Clients']);
  });

  // When this fails, a label write that lands while the catalog is being
  // stored flashes the Labels dialog's failed state.
  it('reads once more before calling an answer the cache could not store an error', async () => {
    server.unstored = 1;
    const { reader } = await open();
    await vi.waitFor(() => expect(reads).toHaveLength(2));
    await vi.waitFor(() => expect(reader.isSuccess).toBe(true));
    expect(reader.isError).toBe(false);
  });

  // When this fails, typing a label search sends a catalog read per keystroke.
  it('reads nothing more while what enables it changes but stays on', async () => {
    const [typed, setTyped] = createSignal('label:t');
    await mount(() => typed().startsWith('label:'));

    setTyped('label:tr');
    setTyped('label:tra');
    await new Promise((resolve) => setTimeout(resolve, 20));

    expect(reads).toHaveLength(0);
  });

  it('mounts from the cache alone within five minutes of a stored answer', async () => {
    const { close } = await open();
    close();
    reads.length = 0;

    await open();
    expect(reads.map((read) => read.context.requestPolicy)).toEqual([
      'cache-first',
    ]);
  });

  it('reads the server as it mounts once a change marked the catalog stale', async () => {
    const { close } = await open();
    close();
    await refreshEmailLabels();
    reads.length = 0;

    await open();
    expect(reads.map((read) => read.context.requestPolicy)).toEqual([
      'cache-and-network',
    ]);
  });
});

describe('refreshEmailLabels', () => {
  it('reads once for every reader in the tab', async () => {
    const sidebar = await mount();
    const dialog = await mount();

    server.names = ['Customers'];
    await refreshEmailLabels();

    await vi.waitFor(() => expect(names(sidebar)).toEqual(['Customers']));
    expect(names(dialog)).toEqual(['Customers']);
    expect(reads).toHaveLength(1);
  });

  it('reads nothing with no reader mounted, as the next one reads the server', async () => {
    await refreshEmailLabels();
    expect(reads).toHaveLength(0);
  });

  // When this fails, a change pushed while the gateway was down shows only
  // after a reload.
  it('reads again when the gateway reconnects', async () => {
    const reader = await mount();
    server.names = ['Customers'];

    for (const reconnect of reconnects) reconnect();

    await vi.waitFor(() => expect(names(reader)).toEqual(['Customers']));
    expect(reads).toHaveLength(1);
  });

  it('never rejects, so a label write that succeeded never looks failed', async () => {
    await mount();
    server.fails = true;
    await expect(refreshEmailLabels()).resolves.toBeUndefined();
  });
});
