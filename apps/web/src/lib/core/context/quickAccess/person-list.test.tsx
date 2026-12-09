import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import type { CacheChangeListener } from '@graphql-cache/host/types';
import type { PeopleCache } from '@graphql-cache/people/host';
import { unsupportedContactSync } from '@graphql-cache/people/test-support';
import { parseCacheRevision } from '@graphql-cache/protocol';
import {
  fetchContactDirectoryByIds,
  fetchContactDirectoryPage,
  fetchContactReferencePage,
} from '@service-storage/graphql-contacts';
import { render } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createEffect, createMemo, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { createPersonList } from './person-list';

vi.mock('@queries/contacts/backfill', () => ({
  loadContactCheckpoint: () => ({ pages: 200, completedAt: 1 }),
}));
vi.mock('@service-storage/graphql-contacts', () => ({
  fetchContactDirectoryPage: vi.fn(),
  fetchContactReferencePage: vi.fn(),
  fetchContactDirectoryByIds: vi.fn(),
}));
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it('lists further property pages below the first, forwards queries, and retains no query/name history', async () => {
  vi.useFakeTimers();
  const viewer = 'macro|viewer@example.com';
  const search = vi
    .fn<PeopleCache['search']>()
    .mockImplementation(async (request) => {
      const id = request.cursor ? 'next' : 'first';
      return {
        kind: 'page',
        policyVersion: 5,
        people: [
          {
            recordKey: `GraphqlContact:${id}`,
            userId: `macro|${id}@example.com`,
            email: `${id}@example.com`,
            name: request.query || id,
            lastInteractionMs: 0,
            matchRank: 2,
            score: 1,
            timestampMs: 0,
          },
        ],
        truncated: !request.cursor,
        nextCursor: request.cursor ? null : 'rank-position',
      };
    });
  const host = {
    ...createNoopCacheHost(),
    disabled: false,
    currentStorageGeneration: async () =>
      '00000000-0000-4000-8000-000000000001',
    readQuery: async () => ({
      kind: 'hit' as const,
      data: { user: { id: viewer } },
    }),
    people: {
      ...unsupportedContactSync,
      readSql: vi
        .fn<PeopleCache['readSql']>()
        .mockResolvedValue({ kind: 'unsupported' }),
      resolveReferences: vi.fn<PeopleCache['resolveReferences']>(),
      search,
      context: vi.fn<PeopleCache['context']>(),
      update: vi.fn<PeopleCache['update']>(),
    },
  };
  const client = new QueryClient();
  const [query, setQuery] = createSignal('');
  let list: ReturnType<typeof createPersonList> | undefined;
  let committed = Promise.withResolvers<void>();
  function Harness() {
    list = createPersonList({
      scope: () => ({ userId: viewer, host }),
      search: query,
      enabled: () => true,
      // Property pickers list each further page below the earlier ones.
      policy: () => ({ mode: 'property', excluded: [viewer] }),
      activity: () => new Map(),
      conversation: () => undefined,
      excluded: () => false,
    });
    createEffect(() => {
      if (list?.items().length) committed.resolve();
    });
    return null;
  }
  const mounted = render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  await vi.advanceTimersByTimeAsync(200);
  await committed.promise;
  expect(list?.items().map((item) => item.id)).toEqual([
    'macro|first@example.com',
  ]);
  committed = Promise.withResolvers<void>();
  const next = list?.loadMore();
  await vi.runOnlyPendingTimersAsync();
  await next;
  await committed.promise;
  expect(list?.items().map((item) => item.id)).toEqual([
    'macro|first@example.com',
    'macro|next@example.com',
  ]);
  expect(list?.hasMore()).toBe(false);
  for (let i = 0; i < 10; i++) {
    committed = Promise.withResolvers<void>();
    setQuery(`name-${i}`);
    await vi.advanceTimersByTimeAsync(200);
    await committed.promise;
    await vi.runOnlyPendingTimersAsync();
    expect(client.getQueryCache().getAll()).toHaveLength(1);
    expect(list?.items()).toHaveLength(1);
  }
  expect(search).toHaveBeenLastCalledWith(
    expect.objectContaining({
      query: 'name-9',
      cursor: undefined,
      limit: 50,
      excluded: [viewer],
    })
  );
  mounted.unmount();
  await vi.runOnlyPendingTimersAsync();
  expect(client.getQueryCache().getAll()).toHaveLength(0);
  client.clear();
});

it('keeps still-matching people listed while the next read is pending', async () => {
  vi.useFakeTimers();
  const viewer = 'macro|viewer@example.com';
  const directory = ['Jacob Adams', 'Jacob Baker', 'Jane Cole'];
  let changed: CacheChangeListener | undefined;
  const search = vi
    .fn<PeopleCache['search']>()
    .mockImplementation(async (request) => ({
      kind: 'page',
      policyVersion: 5,
      people: directory
        .filter((name) => name.toLowerCase().includes(request.query))
        .map((name) => {
          const id = name.toLowerCase().replace(' ', '.');
          return {
            recordKey: `GraphqlContact:${id}`,
            userId: `macro|${id}@example.com`,
            email: `${id}@example.com`,
            name,
            lastInteractionMs: 0,
            matchRank: 2,
            score: 1,
            timestampMs: 0,
          };
        }),
      truncated: false,
      nextCursor: null,
    }));
  const host = {
    ...createNoopCacheHost(),
    disabled: false,
    currentStorageGeneration: async () =>
      '00000000-0000-4000-8000-000000000001',
    readQuery: async () => ({
      kind: 'hit' as const,
      data: { user: { id: viewer } },
    }),
    onCacheChanged: (callback: CacheChangeListener) => {
      changed = callback;
      return () => {};
    },
    people: {
      ...unsupportedContactSync,
      readSql: vi
        .fn<PeopleCache['readSql']>()
        .mockResolvedValue({ kind: 'unsupported' }),
      resolveReferences: vi.fn<PeopleCache['resolveReferences']>(),
      search,
      context: vi.fn<PeopleCache['context']>(),
      update: vi.fn<PeopleCache['update']>(),
    },
  };
  vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('visible');
  const client = new QueryClient();
  const [query, setQuery] = createSignal('j');
  let list: ReturnType<typeof createPersonList> | undefined;
  function Harness() {
    list = createPersonList({
      scope: () => ({ userId: viewer, host }),
      search: query,
      enabled: () => true,
      policy: () => ({ mode: 'command', excluded: [] }),
      activity: () => new Map(),
      conversation: () => undefined,
      excluded: () => false,
    });
    return null;
  }
  const mounted = render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  const names = () => list?.items().map((item) => item.data.name);
  await vi.advanceTimersByTimeAsync(500);
  expect(names()).toEqual(directory);

  // Typing narrows what is shown at once; the read for the new text lands later.
  setQuery('jac');
  expect(names()).toEqual(['Jacob Adams', 'Jacob Baker']);
  await vi.advanceTimersByTimeAsync(500);
  expect(names()).toEqual(['Jacob Adams', 'Jacob Baker']);
  expect(search).toHaveBeenLastCalledWith(
    expect.objectContaining({ query: 'jac' })
  );

  // A contact change re-reads the page without emptying it, and a re-read
  // that finds the same people keeps the listed rows.
  const listed = list?.items();
  changed?.(parseCacheRevision('2'), { searchChangedBuckets: ['person'] });
  await vi.advanceTimersByTimeAsync(0);
  expect(names()).toEqual(['Jacob Adams', 'Jacob Baker']);
  await vi.advanceTimersByTimeAsync(1000);
  expect(names()).toEqual(['Jacob Adams', 'Jacob Baker']);
  expect(search.mock.calls.length).toBeGreaterThan(2);
  expect(list?.items()).toBe(listed);

  mounted.unmount();
  await vi.runOnlyPendingTimersAsync();
  client.clear();
  vi.restoreAllMocks();
});

it('keeps a still-matching person listed from the moment the text settles until its read lands', async () => {
  vi.useFakeTimers();
  const viewer = 'macro|viewer@example.com';
  const ada = {
    recordKey: 'GraphqlContact:ada',
    userId: 'macro|ada@example.com',
    email: 'ada@example.com',
    name: 'Ada',
    lastInteractionMs: 0,
    matchRank: 2,
    score: 1,
    timestampMs: 0,
  };
  const page = {
    kind: 'page' as const,
    policyVersion: 5,
    people: [ada],
    truncated: false,
    nextCursor: null,
  };
  // The read for the typed text is held, so the list sits between its text
  // settling and that read landing.
  const held = Promise.withResolvers<typeof page>();
  const search = vi
    .fn<PeopleCache['search']>()
    .mockImplementation(async (request) =>
      request.query ? held.promise : page
    );
  const host = {
    ...createNoopCacheHost(),
    disabled: false,
    currentStorageGeneration: async () =>
      '00000000-0000-4000-8000-000000000001',
    readQuery: async () => ({
      kind: 'hit' as const,
      data: { user: { id: viewer } },
    }),
    people: {
      ...unsupportedContactSync,
      readSql: vi
        .fn<PeopleCache['readSql']>()
        .mockResolvedValue({ kind: 'unsupported' }),
      resolveReferences: vi.fn<PeopleCache['resolveReferences']>(),
      search,
      context: vi.fn<PeopleCache['context']>(),
      update: vi.fn<PeopleCache['update']>(),
    },
  };
  const client = new QueryClient();
  const [query, setQuery] = createSignal('');
  let list: ReturnType<typeof createPersonList> | undefined;
  const listed: number[] = [];
  function Harness() {
    // A mention menu: its text arrives debounced, so the list reads at once.
    list = createPersonList({
      scope: () => ({ userId: viewer, host }),
      search: query,
      enabled: () => true,
      policy: () => ({ mode: 'mention', excluded: [] }),
      activity: () => new Map(),
      conversation: () => undefined,
      excluded: () => false,
    });
    // Like a menu, read the rows next to whether the list is loading. A pure
    // computation runs before the query takes up a new key, so it sees each
    // step of the update.
    createMemo(() => {
      list?.isLoading();
      listed.push(list?.items().length ?? 0);
    });
    return null;
  }
  const mounted = render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  const names = () => list?.items().map((item) => item.data.name);
  await vi.advanceTimersByTimeAsync(500);
  expect(names()).toEqual(['Ada']);

  listed.length = 0;
  setQuery('ada');
  await vi.advanceTimersByTimeAsync(500);
  expect(search).toHaveBeenLastCalledWith(
    expect.objectContaining({ query: 'ada' })
  );
  // Ada stays listed throughout: an empty menu here closes on Enter without
  // inserting the mention.
  expect(names()).toEqual(['Ada']);
  expect(listed).not.toContain(0);

  held.resolve(page);
  await vi.advanceTimersByTimeAsync(0);
  expect(names()).toEqual(['Ada']);
  expect(listed).not.toContain(0);

  mounted.unmount();
  await vi.runOnlyPendingTimersAsync();
  client.clear();
});

it('lists the next page below the first when pages are appended', async () => {
  vi.useFakeTimers();
  const viewer = 'macro|viewer@example.com';
  const person = (id: string) => ({
    recordKey: `GraphqlContact:${id}`,
    userId: `macro|${id}@example.com`,
    email: `${id}@example.com`,
    name: id,
    lastInteractionMs: 0,
    matchRank: 2,
    score: 1,
    timestampMs: 0,
  });
  const search = vi
    .fn<PeopleCache['search']>()
    .mockImplementation(async (request) => ({
      kind: 'page',
      policyVersion: 5,
      people: request.cursor
        ? [person('first-b'), person('next-a'), person('next-b')]
        : [person('first-a'), person('first-b')],
      truncated: !request.cursor,
      nextCursor: request.cursor ? null : 'rank-position',
    }));
  const host = {
    ...createNoopCacheHost(),
    disabled: false,
    currentStorageGeneration: async () =>
      '00000000-0000-4000-8000-000000000001',
    readQuery: async () => ({
      kind: 'hit' as const,
      data: { user: { id: viewer } },
    }),
    people: {
      ...unsupportedContactSync,
      readSql: vi
        .fn<PeopleCache['readSql']>()
        .mockResolvedValue({ kind: 'unsupported' }),
      resolveReferences: vi.fn<PeopleCache['resolveReferences']>(),
      search,
      context: vi.fn<PeopleCache['context']>(),
      update: vi.fn<PeopleCache['update']>(),
    },
  };
  const client = new QueryClient();
  let list: ReturnType<typeof createPersonList> | undefined;
  function Harness() {
    list = createPersonList({
      scope: () => ({ userId: viewer, host }),
      search: () => '',
      enabled: () => true,
      policy: () => ({ mode: 'command', excluded: [] }),
      activity: () => new Map(),
      conversation: () => undefined,
      excluded: () => false,
    });
    return null;
  }
  const mounted = render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  const names = () => list?.items().map((item) => item.data.name);
  await vi.advanceTimersByTimeAsync(500);
  expect(names()).toEqual(['first-a', 'first-b']);
  const window = list?.windowKey?.();
  expect(window).toBeDefined();
  expect(list?.hasMore()).toBe(true);

  const next = list?.loadMore();
  // Nothing already listed leaves while the page loads.
  expect(names()).toEqual(['first-a', 'first-b']);
  await vi.advanceTimersByTimeAsync(500);
  await next;
  expect(names()).toEqual(['first-a', 'first-b', 'next-a', 'next-b']);
  expect(list?.items().map((item) => item.personOrder)).toEqual([0, 1, 2, 3]);
  expect(list?.windowKey?.()).toBe(window);
  expect(list?.hasMore()).toBe(false);

  mounted.unmount();
  await vi.runOnlyPendingTimersAsync();
  client.clear();
});

it('lists a typed teammate first when a tab without the cache reads people from the server', async () => {
  vi.useFakeTimers();
  const viewer = 'macro|viewer@example.com';
  const contact = (email: string, name: string) => ({
    __typename: 'GraphqlContact' as const,
    id: `contact-${email}`,
    userId: `macro|${email}`,
    email,
    name,
  });
  // The server's page is in contact-ID order: three loose matches, with the
  // people named Teo past its end.
  vi.mocked(fetchContactDirectoryPage).mockResolvedValue({
    user: {
      id: viewer,
      contacts: {
        nodes: [
          contact('1teo@example.com', 'Stevie Leon'),
          contact('mateo@example.com', 'Mateo Rossi'),
          contact('otto@example.com', 'Tate Eton'),
        ],
        nextCursor: 'next',
      },
    },
  });
  // Its exact search reaches one stranger; the teammates sort beyond its scan.
  vi.mocked(fetchContactReferencePage).mockResolvedValue({
    user: {
      id: viewer,
      contacts: {
        nodes: [contact('teo.adams@example.com', 'Teo Adams')],
        nextCursor: 'more',
      },
    },
  });
  vi.mocked(fetchContactDirectoryByIds).mockResolvedValue({
    user: {
      id: viewer,
      contactsByUserIds: [
        contact('teo.nys@example.com', 'Teo Nys'),
        contact('teo.zed@example.com', 'Teo Zed'),
        contact('zoe@example.com', 'Zoe Hart'),
      ],
    },
  });
  const client = new QueryClient();
  let list: ReturnType<typeof createPersonList> | undefined;
  function Harness() {
    const [query] = createSignal('teo');
    list = createPersonList({
      // No cache host: this tab reads the server.
      scope: () => ({ userId: viewer }),
      search: query,
      enabled: () => true,
      policy: () => ({ mode: 'mention', excluded: [] }),
      activity: () =>
        new Map([['macro|teo.zed@example.com', '2026-03-01T00:00:00Z']]),
      teammates: () =>
        new Set([
          'macro|teo.nys@example.com',
          'macro|teo.zed@example.com',
          'macro|zoe@example.com',
        ]),
      conversation: () => undefined,
      excluded: () => false,
    });
    return null;
  }
  const mounted = render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  await vi.advanceTimersByTimeAsync(0);
  expect(list?.items().map((item) => item.data.name)).toEqual([
    // The teammate the viewer messages, the teammate they never did, then the
    // stranger with the same first name; the server's loose matches follow.
    'Teo Zed',
    'Teo Nys',
    'Teo Adams',
    'Stevie Leon',
    'Mateo Rossi',
    'Tate Eton',
  ]);
  expect(list?.items().map((item) => item.personOrder)).toEqual([
    0, 1, 2, 3, 4, 5,
  ]);
  expect(fetchContactDirectoryByIds).toHaveBeenCalledWith(
    [
      'macro|teo.nys@example.com',
      'macro|teo.zed@example.com',
      'macro|zoe@example.com',
    ],
    expect.anything()
  );

  mounted.unmount();
  await vi.runOnlyPendingTimersAsync();
  client.clear();
});

it('keeps the order of a server page read for a late cache only when the page ranked the people its text names', async () => {
  vi.useFakeTimers();
  const viewer = 'macro|viewer@example.com';
  const contact = (email: string, name: string) => ({
    __typename: 'GraphqlContact' as const,
    id: `contact-${email}`,
    userId: `macro|${email}`,
    email,
    name,
  });
  vi.mocked(fetchContactDirectoryPage).mockResolvedValue({
    user: {
      id: viewer,
      contacts: {
        nodes: [
          contact('mateo@example.com', 'Mateo Rossi'),
          contact('teo.nys@example.com', 'Teo Nys'),
        ],
        nextCursor: null,
      },
    },
  });
  vi.mocked(fetchContactReferencePage).mockResolvedValue({
    user: { id: viewer, contacts: { nodes: [], nextCursor: null } },
  });
  vi.mocked(fetchContactDirectoryByIds).mockResolvedValue({
    user: { id: viewer, contactsByUserIds: [] },
  });
  // A cache that never answers: after the budget the server lists the people.
  const host = {
    ...createNoopCacheHost(),
    disabled: false,
    currentStorageGeneration: async () =>
      '00000000-0000-4000-8000-000000000001',
    readQuery: () => new Promise<never>(() => {}),
    people: {
      ...unsupportedContactSync,
      readSql: vi
        .fn<PeopleCache['readSql']>()
        .mockResolvedValue({ kind: 'unsupported' }),
      resolveReferences: vi.fn<PeopleCache['resolveReferences']>(),
      search: vi.fn<PeopleCache['search']>(),
      context: vi.fn<PeopleCache['context']>(),
      update: vi.fn<PeopleCache['update']>(),
    },
  };
  const client = new QueryClient();
  const [query, setQuery] = createSignal('');
  let list: ReturnType<typeof createPersonList> | undefined;
  function Harness() {
    list = createPersonList({
      scope: () => ({ userId: viewer, host }),
      search: query,
      enabled: () => true,
      localBudgetMs: 2_000,
      policy: () => ({ mode: 'mention', excluded: [] }),
      activity: () => new Map(),
      teammates: () => new Set(['macro|teo.nys@example.com']),
      conversation: () => undefined,
      excluded: () => false,
    });
    return null;
  }
  const mounted = render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));

  // Browsing: the server's order means nothing, so the rows carry none.
  await vi.advanceTimersByTimeAsync(2_000);
  expect(list?.items().map((item) => item.data.name)).toEqual([
    'Mateo Rossi',
    'Teo Nys',
  ]);
  expect(list?.items().map((item) => item.personOrder)).toEqual([
    undefined,
    undefined,
  ]);

  // A typed search: the page ranked the person the text names, and that
  // order is the window's.
  setQuery('teo');
  await vi.advanceTimersByTimeAsync(2_000);
  expect(list?.items().map((item) => item.data.name)).toEqual([
    'Teo Nys',
    'Mateo Rossi',
  ]);
  expect(list?.items().map((item) => item.personOrder)).toEqual([0, 1]);

  mounted.unmount();
  await vi.runOnlyPendingTimersAsync();
  client.clear();
});

it('hides automated contacts in recipient mode until their full address is typed while keeping them in property mode', async () => {
  vi.useFakeTimers();
  const viewer = 'macro|viewer@example.com';
  const contacts = [
    {
      __typename: 'GraphqlContact' as const,
      id: 'contact-alice',
      userId: 'macro|alice@example.com',
      email: 'alice@example.com',
      name: 'Alice',
    },
    {
      __typename: 'GraphqlContact' as const,
      id: 'contact-noreply',
      userId: 'macro|noreply@example.com',
      email: 'noreply@example.com',
      name: 'No Reply',
    },
    {
      __typename: 'GraphqlContact' as const,
      id: 'contact-notifications',
      userId: 'macro|notifications@example.com',
      email: 'notifications@example.com',
      name: 'Alerts',
    },
  ];
  vi.mocked(fetchContactDirectoryPage).mockImplementation(async (args) => {
    const q = (args.search ?? '').trim().toLowerCase();
    return {
      user: {
        id: viewer,
        contacts: {
          nodes: contacts.filter(
            (contact) =>
              !q ||
              contact.email.toLowerCase().includes(q) ||
              contact.name.toLowerCase().includes(q)
          ),
          nextCursor: null,
        },
      },
    };
  });
  vi.mocked(fetchContactReferencePage).mockResolvedValue({
    user: { id: viewer, contacts: { nodes: [], nextCursor: null } },
  });
  vi.mocked(fetchContactDirectoryByIds).mockImplementation(async (ids) => ({
    user: {
      id: viewer,
      contactsByUserIds: contacts.filter((contact) =>
        ids.includes(contact.userId)
      ),
    },
  }));

  const client = new QueryClient();
  const [query, setQuery] = createSignal('');
  let recipientList: ReturnType<typeof createPersonList> | undefined;
  let propertyList: ReturnType<typeof createPersonList> | undefined;
  function Harness() {
    recipientList = createPersonList({
      scope: () => ({ userId: viewer }),
      search: query,
      enabled: () => true,
      policy: () => ({ mode: 'recipient', excluded: [] }),
      activity: () => new Map(),
      conversation: () => undefined,
      excluded: () => false,
    });
    propertyList = createPersonList({
      scope: () => ({ userId: viewer }),
      search: query,
      enabled: () => true,
      policy: () => ({ mode: 'property', excluded: [] }),
      activity: () => new Map(),
      conversation: () => undefined,
      excluded: () => false,
    });
    return null;
  }
  const mounted = render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  const recipientEmails = () =>
    recipientList?.items().map((item) => item.data.email);
  const propertyEmails = () =>
    propertyList?.items().map((item) => item.data.email);

  // Empty browse hides automated mailboxes in recipient mode but lists them in property mode.
  await vi.advanceTimersByTimeAsync(200);
  expect(recipientEmails()).toEqual(['alice@example.com']);
  expect(propertyEmails()).toEqual([
    'alice@example.com',
    'noreply@example.com',
    'notifications@example.com',
  ]);

  // Partial query hides automated mailboxes in recipient mode and debounces for 200ms.
  const readsBeforePartial = vi.mocked(fetchContactDirectoryPage).mock.calls
    .length;
  setQuery('noreply');
  await vi.advanceTimersByTimeAsync(100);
  expect(vi.mocked(fetchContactDirectoryPage).mock.calls.length).toBe(
    readsBeforePartial
  );
  await vi.advanceTimersByTimeAsync(100);
  expect(recipientEmails()).toEqual([]);
  expect(propertyEmails()).toEqual(['noreply@example.com']);

  // Typing the full address reveals the automated contact in recipient mode.
  setQuery('NOREPLY@example.com');
  await vi.advanceTimersByTimeAsync(200);
  expect(recipientEmails()).toEqual(['noreply@example.com']);

  // Backspacing to a partial address immediately hides it while the next read is pending.
  setQuery('noreply@example.c');
  expect(recipientEmails()).toEqual([]);
  await vi.advanceTimersByTimeAsync(200);
  expect(recipientEmails()).toEqual([]);

  // Ordinary contacts remain unaffected.
  setQuery('alice');
  await vi.advanceTimersByTimeAsync(200);
  expect(recipientEmails()).toEqual(['alice@example.com']);

  mounted.unmount();
  await vi.runOnlyPendingTimersAsync();
  client.clear();
});

it('ranks an exact-name match above a contains-only match in recipient mode while hiding automated matches', async () => {
  vi.useFakeTimers();
  const viewer = 'macro|viewer@example.com';
  const contacts = [
    {
      __typename: 'GraphqlContact' as const,
      id: 'contact-banjo',
      userId: 'macro|banjo@example.com',
      email: 'banjo@example.com',
      name: 'Banjo',
    },
    {
      __typename: 'GraphqlContact' as const,
      id: 'contact-noreply-jo',
      userId: 'macro|noreply-jo@example.com',
      email: 'noreply-jo@example.com',
      name: 'Jo',
    },
    {
      __typename: 'GraphqlContact' as const,
      id: 'contact-john',
      userId: 'macro|john@example.com',
      email: 'john@example.com',
      name: 'John',
    },
    {
      __typename: 'GraphqlContact' as const,
      id: 'contact-jo',
      userId: 'macro|jo@example.com',
      email: 'jo@example.com',
      name: 'Jo',
    },
  ];
  vi.mocked(fetchContactDirectoryPage).mockResolvedValue({
    user: {
      id: viewer,
      contacts: { nodes: contacts, nextCursor: null },
    },
  });
  vi.mocked(fetchContactReferencePage).mockResolvedValue({
    user: { id: viewer, contacts: { nodes: [], nextCursor: null } },
  });
  vi.mocked(fetchContactDirectoryByIds).mockResolvedValue({
    user: { id: viewer, contactsByUserIds: [] },
  });

  const client = new QueryClient();
  let list: ReturnType<typeof createPersonList> | undefined;
  function Harness() {
    list = createPersonList({
      scope: () => ({ userId: viewer }),
      search: () => 'jo',
      enabled: () => true,
      policy: () => ({ mode: 'recipient', excluded: [] }),
      activity: () => new Map(),
      conversation: () => undefined,
      excluded: () => false,
    });
    return null;
  }
  const mounted = render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  try {
    await vi.advanceTimersByTimeAsync(200);
    // Exact name (Jo) ranks before word-prefix (John), then contains-only (Banjo);
    // the automated mailbox named Jo stays hidden.
    expect(list?.items().map((item) => item.data.email)).toEqual([
      'jo@example.com',
      'john@example.com',
      'banjo@example.com',
    ]);
  } finally {
    mounted.unmount();
    await vi.runOnlyPendingTimersAsync();
    client.clear();
  }
});

it.each([200, 400])(
  'keeps recipient-mode person window bounded and ignores unrelated cache writes at %i contacts',
  async (totalContacts) => {
    vi.useFakeTimers();
    const viewer = 'macro|viewer@example.com';
    let changed: CacheChangeListener | undefined;
    const directory = Array.from({ length: totalContacts }, (_, index) => ({
      recordKey: `GraphqlContact:p-${index}`,
      userId: `macro|person-${index}@example.com`,
      email: `person-${index}@example.com`,
      name: `Person ${index}`,
      lastInteractionMs: totalContacts - index,
      matchRank: 2,
      score: 1,
      timestampMs: totalContacts - index,
    }));
    const search = vi
      .fn<PeopleCache['search']>()
      .mockImplementation(async (request) => ({
        kind: 'page',
        policyVersion: 8,
        people: directory.slice(0, request.limit),
        truncated: directory.length > request.limit,
        nextCursor: directory.length > request.limit ? 'page-2' : null,
      }));
    const host = {
      ...createNoopCacheHost(),
      disabled: false,
      currentStorageGeneration: async () =>
        '00000000-0000-4000-8000-000000000001',
      readQuery: async () => ({
        kind: 'hit' as const,
        data: { user: { id: viewer } },
      }),
      onCacheChanged: (callback: CacheChangeListener) => {
        changed = callback;
        return () => {};
      },
      people: {
        ...unsupportedContactSync,
        readSql: vi
          .fn<PeopleCache['readSql']>()
          .mockResolvedValue({ kind: 'unsupported' }),
        resolveReferences: vi.fn<PeopleCache['resolveReferences']>(),
        search,
        context: vi.fn<PeopleCache['context']>(),
        update: vi.fn<PeopleCache['update']>(),
      },
    };
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('visible');
    const client = new QueryClient();
    let list: ReturnType<typeof createPersonList> | undefined;
    function Harness() {
      list = createPersonList({
        scope: () => ({ userId: viewer, host }),
        search: () => '',
        enabled: () => true,
        policy: () => ({ mode: 'recipient', excluded: [] }),
        activity: () => new Map(),
        conversation: () => undefined,
        excluded: () => false,
      });
      return null;
    }
    const mounted = render(() => (
      <QueryClientProvider client={client}>
        <Harness />
      </QueryClientProvider>
    ));
    try {
      await vi.advanceTimersByTimeAsync(200);
      expect(search).toHaveBeenCalledTimes(1);
      expect(search).toHaveBeenLastCalledWith(
        expect.objectContaining({ mode: 'recipient', limit: 50 })
      );
      expect(list?.items()).toHaveLength(50);

      // An unrelated bucket write causes 0 re-reads.
      changed?.(parseCacheRevision('2'), {
        searchChangedBuckets: ['document'],
      });
      await vi.advanceTimersByTimeAsync(1_000);
      expect(search).toHaveBeenCalledTimes(1);

      // A person cache write re-reads one bounded page.
      changed?.(parseCacheRevision('3'), { searchChangedBuckets: ['person'] });
      await vi.advanceTimersByTimeAsync(1_000);
      expect(search).toHaveBeenCalledTimes(2);
      expect(list?.items()).toHaveLength(50);
    } finally {
      mounted.unmount();
      await vi.runOnlyPendingTimersAsync();
      client.clear();
    }
  }
);
