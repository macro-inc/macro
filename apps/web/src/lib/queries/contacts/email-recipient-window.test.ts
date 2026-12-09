import type { IUser } from '@core/user/types';
import type { DateValue } from '@core/util/date';
import { parseCacheRevision } from '@graphql-cache/protocol';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createComponent, createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { emailRecipientScoresQueryOptions } from '../email/recipient-scores';
import type { ContactDirectoryPage, readContactDirectory } from './directory';
import type { ContactWindowHost } from './directory-query';
import { createContactRecipientSource } from './recipient-window';

const VIEWER = 'macro|viewer@example.com';

async function flush() {
  await Promise.resolve();
  await vi.advanceTimersByTimeAsync(250);
  await Promise.resolve();
}

function makeFakeHost() {
  let revision = 0;
  type Listener = Parameters<ContactWindowHost['onCacheChanged']>[0];
  const listeners = new Set<Listener>();
  const host: ContactWindowHost = {
    clientId: 'fake-cache',
    disabled: false,
    currentStorageGeneration: async () =>
      '00000000-0000-4000-8000-000000000001',
    readQuery: async () => ({
      kind: 'miss',
      revision: 0,
      generation: '00000000-0000-4000-8000-000000000001',
      readTimeMs: 0,
    }),
    readRecordsByKeys: async () => ({
      records: [],
      revision: parseCacheRevision('0'),
      generation: '00000000-0000-4000-8000-000000000001',
    }),
    people: undefined,
    onCacheChanged: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    onCacheGenerationChanged: () => () => {},
  };
  return {
    host,
    emit(event: { searchBuckets?: string[]; typenames?: string[] }) {
      const nextRevision = parseCacheRevision(String(++revision));
      const changes = {
        changedKeys: [],
        changedTypenames: event.typenames ?? [],
        searchChangedBuckets: event.searchBuckets,
      };
      for (const listener of listeners) listener(nextRevision, changes);
    },
  };
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

it('ranks frequent local-part correspondents first on server fallback in emailRecipient mode', async () => {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const users: IUser[] = [
    {
      id: 'macro|jdo.dir@example.com',
      email: 'jdo.dir@example.com',
      name: 'Jdo Directory',
    },
    {
      id: 'macro|jdo.dm@example.com',
      email: 'jdo.dm@example.com',
      name: 'Jdo Dm',
    },
    {
      id: 'macro|jdo@example.com',
      email: 'jdo@example.com',
      name: 'Jdo Once',
    },
    {
      id: 'macro|jdoe@example.com',
      email: 'jdoe@example.com',
      name: 'Jordan Doe',
    },
  ];
  const reader: typeof readContactDirectory = vi.fn(
    async (_viewer, _host, request): Promise<ContactDirectoryPage> => ({
      users,
      named: {
        exactLocalPart:
          request.query === 'jdo' ? ['macro|jdo@example.com'] : [],
        exact: ['macro|jdo.dir@example.com', 'macro|jdo.dm@example.com'],
        wordStart: ['macro|jdoe@example.com'],
      },
      query: request.query,
      source: 'server',
      sync: 'unavailable',
      offline: false,
      nextCursor: null,
    })
  );

  let dispose!: () => void;
  let source!: ReturnType<typeof createContactRecipientSource>;
  createRoot((cleanup) => {
    dispose = cleanup;
    const [search] = createSignal('jdo');
    const [enabled] = createSignal(true);
    const emailScores = () =>
      new Map<string, number>([
        ['macro|jdoe@example.com', 1_796_000_000_000],
        ['macro|jdo@example.com', 1_790_000_000_000],
      ]);
    const directMessages = () =>
      new Map<string, DateValue>([
        ['macro|jdo.dm@example.com', new Date(1_796_500_000_000)],
      ]);
    function Harness() {
      source = createContactRecipientSource(
        () => ({ userId: VIEWER }),
        {
          search,
          enabled,
          selfId: () => VIEWER,
          includeSelf: () => false,
        },
        () => false,
        reader,
        undefined,
        { mode: 'emailRecipient', emailScores, directMessages }
      );
      return null;
    }
    createComponent(QueryClientProvider, {
      client: queryClient,
      get children() {
        return createComponent(Harness, {});
      },
    });
  });

  await flush();
  expect(source.items().map((item) => item.data.email)).toEqual([
    'jdoe@example.com',
    'jdo@example.com',
    'jdo.dm@example.com',
    'jdo.dir@example.com',
  ]);
  dispose();
  queryClient.clear();
});

it('keeps emailRecipient call-site work bounded at N and 2N and ignores unrelated writes', async () => {
  const results: Array<{
    n: number;
    initialReads: number;
    returned: number;
    rendered: number;
    emailRecipientIds: number;
    readsAfterUnrelatedWrite: number;
    readsAfterPersonWrite: number;
  }> = [];

  for (const n of [500, 1_000]) {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const fake = makeFakeHost();
    const corpus: IUser[] = Array.from({ length: n }, (_, index) => ({
      id: `macro|colleague${index}@example.com`,
      email: `colleague${index}@example.com`,
      name: `Colleague ${index}`,
    }));
    let readCount = 0;
    let lastEmailRecipientIds = 0;
    const reader: typeof readContactDirectory = vi.fn(
      async (_viewer, _host, request): Promise<ContactDirectoryPage> => {
        readCount++;
        lastEmailRecipientIds = request.emailRecipients?.length ?? 0;
        const limit = request.limit ?? 50;
        return {
          users: corpus.slice(0, limit),
          query: request.query,
          source: 'cache',
          sync: 'snapshot',
          offline: false,
          nextCursor: null,
        };
      }
    );

    const emailScoresMap = new Map<string, number>();
    for (let i = 0; i < 100; i++) {
      emailScoresMap.set(
        `macro|colleague${i}@example.com`,
        1_796_000_000_000 - i * 1_000
      );
    }

    let dispose!: () => void;
    let source!: ReturnType<typeof createContactRecipientSource>;
    createRoot((cleanup) => {
      dispose = cleanup;
      const [search] = createSignal('col');
      const [enabled] = createSignal(true);
      function Harness() {
        source = createContactRecipientSource(
          () => ({ userId: VIEWER, host: fake.host }),
          {
            search,
            enabled,
            selfId: () => VIEWER,
            includeSelf: () => false,
          },
          () => false,
          reader,
          undefined,
          { mode: 'emailRecipient', emailScores: () => emailScoresMap }
        );
        return null;
      }
      createComponent(QueryClientProvider, {
        client: queryClient,
        get children() {
          return createComponent(Harness, {});
        },
      });
    });

    await flush();
    const initialReads = readCount;
    const rendered = source.items().length;

    // Unrelated cache write (e.g. a Document update) must trigger 0 reads.
    fake.emit({ searchBuckets: ['document'], typenames: ['Document'] });
    await flush();
    const readsAfterUnrelatedWrite = readCount - initialReads;

    // A person cache update triggers 1 re-read.
    fake.emit({ searchBuckets: ['person'], typenames: ['GraphqlContact'] });
    await flush();
    const readsAfterPersonWrite =
      readCount - initialReads - readsAfterUnrelatedWrite;

    results.push({
      n,
      initialReads,
      returned: 50,
      rendered,
      emailRecipientIds: lastEmailRecipientIds,
      readsAfterUnrelatedWrite,
      readsAfterPersonWrite,
    });
    dispose();
    queryClient.clear();
  }

  expect(results).toEqual([
    {
      n: 500,
      initialReads: 1,
      returned: 50,
      rendered: 50,
      emailRecipientIds: 100,
      readsAfterUnrelatedWrite: 0,
      readsAfterPersonWrite: 1,
    },
    {
      n: 1_000,
      initialReads: 1,
      returned: 50,
      rendered: 50,
      emailRecipientIds: 100,
      readsAfterUnrelatedWrite: 0,
      readsAfterPersonWrite: 1,
    },
  ]);
});

it('keeps name-contains matches ahead of emailed address-only matches on server fallback', async () => {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const users: IUser[] = [
    {
      id: 'macro|joann@example.com',
      email: 'joann@example.com',
      name: 'Robert Smith',
    },
    {
      id: 'macro|jane@example.com',
      email: 'jane@example.com',
      name: 'Joanne Smith',
    },
  ];
  const reader: typeof readContactDirectory = vi.fn(
    async (_viewer, _host, request): Promise<ContactDirectoryPage> => ({
      users,
      named: {
        exact: [],
        wordStart: [],
        contains: ['macro|jane@example.com'],
      },
      query: request.query,
      source: 'server',
      sync: 'unavailable',
      offline: false,
      nextCursor: null,
    })
  );

  let dispose!: () => void;
  let source!: ReturnType<typeof createContactRecipientSource>;
  createRoot((cleanup) => {
    dispose = cleanup;
    const [search] = createSignal('ann');
    const [enabled] = createSignal(true);
    const emailScores = () =>
      new Map<string, number>([['macro|joann@example.com', 1_796_000_000_000]]);
    const directMessages = () =>
      new Map<string, DateValue>([
        ['macro|jane@example.com', new Date(1_795_000_000_000)],
      ]);
    function Harness() {
      source = createContactRecipientSource(
        () => ({ userId: VIEWER }),
        {
          search,
          enabled,
          selfId: () => VIEWER,
          includeSelf: () => false,
        },
        () => false,
        reader,
        undefined,
        { mode: 'emailRecipient', emailScores, directMessages }
      );
      return null;
    }
    createComponent(QueryClientProvider, {
      client: queryClient,
      get children() {
        return createComponent(Harness, {});
      },
    });
  });

  await flush();
  expect(source.items().map((item) => item.data.email)).toEqual([
    'jane@example.com',
    'joann@example.com',
  ]);
  dispose();
  queryClient.clear();
});

it('refreshes recipient scores on demand without background polling once staleTime elapses', () => {
  const options = emailRecipientScoresQueryOptions(
    { userId: VIEWER, session: 1 },
    true,
    'inbox-a'
  );
  expect(options.staleTime).toBe(15 * 60 * 1000);
  expect(options.refetchOnWindowFocus).toBe(false);
  expect(options.retryOnMount).toBe(false);
  expect(options.retry).toBe(false);
  expect('refetchInterval' in options).toBe(false);
});
