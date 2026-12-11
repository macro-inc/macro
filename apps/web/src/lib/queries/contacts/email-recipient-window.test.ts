import type { IUser } from '@core/user/types';
import type { DateValue } from '@core/util/date';
import type { PeopleCache } from '@graphql-cache/people/host';
import { unsupportedContactSync } from '@graphql-cache/people/test-support';
import { parseCacheRevision } from '@graphql-cache/protocol';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createComponent, createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { emailRecipientScoresQueryOptions } from '../email/recipient-scores';
import { contactRecordKey } from './contact-key';
import { type ContactDirectoryPage, readContactDirectory } from './directory';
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

it('matches cache-core unified ranking parity on server fallback across email and general profiles, bands, and edges', async () => {
  const NOW = 1_796_000_000_000;
  const DAY = 86_400_000;
  // Exact same fixture scenarios as `cache_core::people::name_search::reader::test`:
  // - weekly emailed prefix (`jdoe@`) vs daily DM-only (`jdo.dm@`) vs 18mo stale exact local-part (`jdo@`)
  // - quiet Band 2 teammate prefix (`jdo.teammate@`) vs Band 0 exact-name stranger (`stranger.exact@`)
  // - Band 0 exact-name stranger vs Band 2 active `Contains`-only (`contains.active@`) vs Band 0 `Contains` vs Address-only
  const users: IUser[] = [
    {
      id: 'macro|other@jdo-corp.example.com',
      email: 'other@jdo-corp.example.com',
      name: 'Other Person',
    },
    {
      id: 'macro|contains.stranger@example.com',
      email: 'contains.stranger@example.com',
      name: 'Ajdonson Stranger',
    },
    {
      id: 'macro|contains.active@example.com',
      email: 'contains.active@example.com',
      name: 'Ajdonson Active',
    },
    {
      id: 'macro|stranger.exact@example.com',
      email: 'stranger.exact@example.com',
      name: 'Jdo',
    },
    {
      id: 'macro|jdo.teammate@example.com',
      email: 'jdo.teammate@example.com',
      name: 'Jordan Teammate',
    },
    {
      id: 'macro|jdo.dm@example.com',
      email: 'jdo.dm@example.com',
      name: 'Jordan Chat',
    },
    {
      id: 'macro|jdo@example.com',
      email: 'jdo@example.com',
      name: 'Stale Exact',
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
        exact: ['macro|stranger.exact@example.com'],
        wordStart: [
          'macro|jdoe@example.com',
          'macro|jdo.dm@example.com',
          'macro|jdo.teammate@example.com',
        ],
        contains: [
          'macro|contains.active@example.com',
          'macro|contains.stranger@example.com',
        ],
      },
      query: request.query,
      source: 'server',
      sync: 'unavailable',
      offline: false,
      nextCursor: null,
    })
  );

  const runProfile = async (affinityProfile: 'email' | 'general') => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    let dispose!: () => void;
    let source!: ReturnType<typeof createContactRecipientSource>;
    createRoot((cleanup) => {
      dispose = cleanup;
      const [search] = createSignal('jdo');
      const [enabled] = createSignal(true);
      const emailScores = () =>
        new Map<string, number>([
          ['macro|jdoe@example.com', NOW - 7 * DAY],
          ['macro|jdo@example.com', NOW - 540 * DAY],
          ['macro|contains.active@example.com', NOW],
          ['macro|other@jdo-corp.example.com', NOW],
        ]);
      const directMessages = () =>
        new Map<string, DateValue>([
          ['macro|jdo.dm@example.com', new Date(NOW)],
          ['macro|contains.active@example.com', new Date(NOW)],
        ]);
      const teammates = () => new Set(['macro|jdo.teammate@example.com']);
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
          teammates,
          {
            affinityProfile,
            matchLocalPart: true,
            excludeAutomated: true,
            emailScores,
            directMessages,
          }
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
    const emails = source.items().map((item) => item.data.email);
    dispose();
    queryClient.clear();
    return emails;
  };

  // Email profile (4x email over Macro): weekly email (`jdoe@`) > daily DM (`jdo.dm@`) >
  // 18mo stale email (`jdo@`) > quiet Band 2 teammate prefix (`jdo.teammate@`) >
  // Band 0 exact-name stranger (`stranger.exact@`) > Band 2 Contains (`contains.active@`) >
  // Band 0 Contains (`contains.stranger@`) > Address-only (`other@jdo-corp.example.com`).
  expect(await runProfile('email')).toEqual([
    'jdoe@example.com',
    'jdo.dm@example.com',
    'jdo@example.com',
    'jdo.teammate@example.com',
    'stranger.exact@example.com',
    'contains.active@example.com',
    'contains.stranger@example.com',
    'other@jdo-corp.example.com',
  ]);

  // General profile (2x Macro over email): flips daily DM (`jdo.dm@`) ahead of
  // weekly email (`jdoe@`) while keeping all band and Contains edges identical!
  expect(await runProfile('general')).toEqual([
    'jdo.dm@example.com',
    'jdoe@example.com',
    'jdo@example.com',
    'jdo.teammate@example.com',
    'stranger.exact@example.com',
    'contains.active@example.com',
    'contains.stranger@example.com',
    'other@jdo-corp.example.com',
  ]);
});

it('keeps unified email recipient call-site work bounded at N and 2N and ignores unrelated writes', async () => {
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
          {
            affinityProfile: 'email',
            matchLocalPart: true,
            excludeAutomated: true,
            emailScores: () => emailScoresMap,
          }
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
        {
          affinityProfile: 'email',
          matchLocalPart: true,
          excludeAutomated: true,
          emailScores,
          directMessages,
        }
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

it('lists the people a Mail search names by how recently they were emailed on a native host before policy 9', async () => {
  const NOW = 1_796_000_000_000;
  const DAY = 86_400_000;
  const GENERATION = '00000000-0000-4000-8000-000000000001';
  const principal = 'macro|wyates@newco.example.com';
  const occasional = 'macro|ann.yates@example.com';
  const person = (email: string, name: string) => ({
    recordKey: contactRecordKey(VIEWER, `macro|${email}`),
    userId: `macro|${email}`,
    name,
    email,
    lastInteractionMs: null,
    directMessage: null,
    matchRank: 2,
    score: 0,
    timestampMs: 0,
  });
  // A policy 5-8 host answers in name tier, then address order: the person
  // the viewer emails most sorts after a directory's worth of namesakes.
  const hostPages: Record<string, ReturnType<typeof person>[]> = {
    yates: [
      person('aaron.yates@example.com', 'Aaron Yates'),
      person('abigail.yates@example.com', 'Abigail Yates'),
      person('ann.yates@example.com', 'Ann Yates'),
    ],
    wy: [
      person('aaron.wyatt@example.com', 'Aaron Wyatt'),
      person('abby.wylie@example.com', 'Abby Wylie'),
    ],
  };
  const cached = new Map(
    [
      [principal, 'Walter Yates'],
      [occasional, 'Ann Yates'],
    ].map(([id, name]) => {
      const recordKey = contactRecordKey(VIEWER, id);
      return [
        recordKey,
        {
          __typename: 'GraphqlContact' as const,
          id: recordKey.replace('GraphqlContact:', ''),
          userId: id,
          email: id.replace('macro|', ''),
          name,
        },
      ];
    })
  );
  const host: ContactWindowHost = {
    clientId: 'native-policy-8',
    currentStorageGeneration: async () => GENERATION,
    readQuery: async () => ({ kind: 'hit', data: { user: { id: VIEWER } } }),
    readRecordsByKeys: async ({ keys }) => ({
      revision: parseCacheRevision('0'),
      records: keys.flatMap((recordKey) => {
        const record = cached.get(recordKey);
        return record ? [{ recordKey, record }] : [];
      }),
    }),
    people: {
      ...unsupportedContactSync,
      search: async (request) => ({
        kind: 'page',
        policyVersion: 8,
        people: hostPages[request.query] ?? [],
        truncated: false,
        nextCursor: null,
      }),
      readSql: vi.fn<PeopleCache['readSql']>(),
      resolveReferences: vi.fn<PeopleCache['resolveReferences']>(),
      context: vi.fn<PeopleCache['context']>(),
      update: vi.fn<PeopleCache['update']>(),
    },
    onCacheChanged: () => () => {},
    onCacheGenerationChanged: () => () => {},
  };
  const run = async (query: string) => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    let dispose!: () => void;
    let source!: ReturnType<typeof createContactRecipientSource>;
    createRoot((cleanup) => {
      dispose = cleanup;
      const [search] = createSignal(query);
      const [enabled] = createSignal(true);
      function Harness() {
        source = createContactRecipientSource(
          () => ({ userId: VIEWER, host }),
          {
            search,
            enabled,
            selfId: () => VIEWER,
            includeSelf: () => false,
          },
          () => false,
          readContactDirectory,
          undefined,
          {
            affinityProfile: 'email',
            matchLocalPart: true,
            excludeAutomated: true,
            // Least recent first: the keyed read answers in this order, so
            // only ranking by correspondence lists the principal first.
            emailScores: () =>
              new Map([
                [occasional, NOW - 60 * DAY],
                [principal, NOW - DAY],
              ]),
          }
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
    const emails = source.items().map((item) => item.data.email);
    dispose();
    queryClient.clear();
    return emails;
  };

  expect(await run('yates')).toEqual([
    'wyates@newco.example.com',
    'ann.yates@example.com',
    'aaron.yates@example.com',
    'abigail.yates@example.com',
  ]);
  // Named only by the start of the address, which this host cannot match.
  expect(await run('wy')).toEqual([
    'wyates@newco.example.com',
    'aaron.wyatt@example.com',
    'abby.wylie@example.com',
  ]);
});

it('keeps the keyed reads of an older native host bounded as scored recipients grow and ignores unrelated writes', async () => {
  const results: Array<{
    n: number;
    keyedReads: number;
    largestKeySet: number;
    keys: number;
    recordsReturned: number;
    rendered: number;
    keyedReadsAfterUnrelatedWrite: number;
    keyedReadsAfterPersonWrite: number;
  }> = [];
  for (const n of [500, 1_000, 2_000]) {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const fake = makeFakeHost();
    const scored = Array.from(
      { length: n },
      (_, index) => `macro|scored${index}@example.com`
    );
    // Every other scored recipient is named by the search; the rest are not.
    const names = new Map(
      scored.map((id, index) => [
        contactRecordKey(VIEWER, id),
        { id, name: index % 2 ? `Colin Scored ${index}` : `Pat ${index}` },
      ])
    );
    let keyedReads = 0;
    let largestKeySet = 0;
    let keys = 0;
    let recordsReturned = 0;
    const host: ContactWindowHost = {
      ...fake.host,
      readQuery: async () => ({ kind: 'hit', data: { user: { id: VIEWER } } }),
      readRecordsByKeys: async ({ keys: requested }) => {
        keyedReads++;
        largestKeySet = Math.max(largestKeySet, requested.length);
        keys += requested.length;
        const records = requested.flatMap((recordKey) => {
          const person = names.get(recordKey);
          return person
            ? [
                {
                  recordKey,
                  record: {
                    __typename: 'GraphqlContact' as const,
                    id: recordKey.replace('GraphqlContact:', ''),
                    userId: person.id,
                    email: person.id.replace('macro|', ''),
                    name: person.name,
                  },
                },
              ]
            : [];
        });
        recordsReturned += records.length;
        return { revision: parseCacheRevision('0'), records };
      },
      people: {
        ...unsupportedContactSync,
        search: async (request) => ({
          kind: 'page',
          policyVersion: 8,
          people: Array.from({ length: request.limit }, (_, index) => ({
            recordKey: contactRecordKey(
              VIEWER,
              `macro|colleague${index}@example.com`
            ),
            userId: `macro|colleague${index}@example.com`,
            name: `Colleague ${index}`,
            email: `colleague${index}@example.com`,
            lastInteractionMs: null,
            directMessage: null,
            matchRank: 2,
            score: 0,
            timestampMs: 0,
          })),
          truncated: true,
          nextCursor: 'next',
        }),
        readSql: vi.fn<PeopleCache['readSql']>(),
        resolveReferences: vi.fn<PeopleCache['resolveReferences']>(),
        context: vi.fn<PeopleCache['context']>(),
        update: vi.fn<PeopleCache['update']>(),
      },
    };
    const scores = new Map(
      scored.map((id, index) => [id, 1_796_000_000_000 - index * 1_000])
    );
    let dispose!: () => void;
    let source!: ReturnType<typeof createContactRecipientSource>;
    createRoot((cleanup) => {
      dispose = cleanup;
      const [search] = createSignal('col');
      const [enabled] = createSignal(true);
      function Harness() {
        source = createContactRecipientSource(
          () => ({ userId: VIEWER, host }),
          {
            search,
            enabled,
            selfId: () => VIEWER,
            includeSelf: () => false,
          },
          () => false,
          readContactDirectory,
          undefined,
          {
            affinityProfile: 'email',
            matchLocalPart: true,
            excludeAutomated: true,
            emailScores: () => scores,
          }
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
    const initial = keyedReads;
    const initialKeys = keys;
    const initialRecords = recordsReturned;
    const rendered = source.items().length;
    fake.emit({ searchBuckets: ['document'], typenames: ['Document'] });
    await flush();
    const afterUnrelated = keyedReads - initial;
    fake.emit({ searchBuckets: ['person'], typenames: ['GraphqlContact'] });
    await flush();
    results.push({
      n,
      keyedReads: initial,
      largestKeySet,
      keys: initialKeys,
      recordsReturned: initialRecords,
      rendered,
      keyedReadsAfterUnrelatedWrite: afterUnrelated,
      keyedReadsAfterPersonWrite: keyedReads - initial - afterUnrelated,
    });
    dispose();
    queryClient.clear();
  }
  // Each keyed read takes at most 500 IDs, and a first page at most two:
  // past 1,000 scored recipients the work stays flat. The page lists the
  // ones the search names with the host's 50 rows, up to the 500-row cap.
  expect(results).toEqual([
    {
      n: 500,
      keyedReads: 1,
      largestKeySet: 500,
      keys: 500,
      recordsReturned: 500,
      rendered: 300,
      keyedReadsAfterUnrelatedWrite: 0,
      keyedReadsAfterPersonWrite: 1,
    },
    {
      n: 1_000,
      keyedReads: 2,
      largestKeySet: 500,
      keys: 1_000,
      recordsReturned: 1_000,
      rendered: 500,
      keyedReadsAfterUnrelatedWrite: 0,
      keyedReadsAfterPersonWrite: 2,
    },
    {
      n: 2_000,
      keyedReads: 2,
      largestKeySet: 500,
      keys: 1_000,
      recordsReturned: 1_000,
      rendered: 500,
      keyedReadsAfterUnrelatedWrite: 0,
      keyedReadsAfterPersonWrite: 2,
    },
  ]);
});
