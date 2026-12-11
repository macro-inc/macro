import type { EmailEntity } from '@entity';
import type { CacheChangeListener } from '@graphql-cache/host/types';
import { CacheUnavailableError } from '@graphql-cache/host/worker-host';
import { parseCacheRevision } from '@graphql-cache/protocol';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import {
  defaultScheduler,
  type InfiniteData,
  InfiniteQueryObserver,
  notifyManager,
  QueryClient,
} from '@tanstack/solid-query';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import {
  followSearchReadStates,
  forgetChangedReadStates,
  forgetMovedReadStates,
  keepRowsAcrossReadStates,
  NO_SEARCH_READ_STATES,
  type ReadStatesAtFetch,
  readStatesAtFetch,
  type SearchReadStates,
  withCachedReadStates,
} from './search-read-state';

const revision = parseCacheRevision('1');

function email(id: string, isRead: boolean): EmailEntity {
  return {
    type: 'email',
    id,
    name: `Thread ${id}`,
    ownerId: 'macro|owner@example.com',
    isRead,
    isDraft: false,
    isImportant: false,
    done: false,
  };
}

function emailResult(threadId: string): UnifiedSearchResponseItem {
  return {
    type: 'email',
    id: threadId,
    thread_id: threadId,
    link_id: 'link-1',
    owner_id: 'macro|owner@example.com',
    user_id: 'macro|owner@example.com',
    participants: [],
    email_message_search_results: [],
    created_at: '2026-12-01T00:00:00Z',
    updated_at: '2026-12-01T00:00:00Z',
    inbox_visible: true,
    is_draft: false,
    is_important: false,
    is_read: true,
  };
}

function fakeCache(readStates: Record<string, boolean>) {
  const listeners = new Set<CacheChangeListener>();
  const reads: string[][] = [];
  const held: Array<() => void> = [];
  const cache = {
    readStates,
    reads,
    listeners,
    /** Holds the next read's answer, with the states it read, until released. */
    holdNext: false,
    held,
    /** Fails the next read with this error. */
    failNext: undefined as Error | undefined,
    host: {
      readRecordsByKeys: async ({ keys }: { keys: string[] }) => {
        reads.push(keys);
        const failure = cache.failNext;
        cache.failNext = undefined;
        if (failure) throw failure;
        const records = keys.flatMap((recordKey) => {
          const id = recordKey.replace('GraphqlSoupEmailThread:', '');
          return id in readStates
            ? [
                {
                  recordKey,
                  record: {
                    __typename: 'GraphqlSoupEmailThread',
                    id,
                    isRead: readStates[id],
                  },
                },
              ]
            : [];
        });
        if (cache.holdNext) {
          cache.holdNext = false;
          await new Promise<void>((release) => held.push(release));
        }
        return { revision, records };
      },
      onCacheChanged: (listener: CacheChangeListener) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
    },
    change: (buckets: string[]) => {
      for (const listener of listeners)
        listener(revision, { searchChangedBuckets: buckets });
    },
  };
  return cache;
}

const disposers: Array<() => void> = [];
afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
  vi.useRealTimers();
});

function follow(
  cache: ReturnType<typeof fakeCache>,
  listed: readonly EmailEntity[]
) {
  const [entities, setEntities] = createSignal(listed);
  const [host, setHost] = createSignal<typeof cache.host | undefined>(
    cache.host
  );
  const [states, setStates] = createSignal<SearchReadStates>(
    NO_SEARCH_READ_STATES
  );
  const updates: SearchReadStates[] = [];
  createRoot((dispose) => {
    disposers.push(dispose);
    followSearchReadStates(host, entities, (next) => {
      updates.push(next);
      setStates(next);
    });
  });
  return { states, updates, setEntities, setHost };
}

it("shows the cache's read state once it has changed since the search ran", () => {
  const row = email('opened', false);

  expect(
    withCachedReadStates([row], { opened: false }, new Map([['opened', true]]))
  ).toEqual([{ ...row, isRead: true }]);
  expect(withCachedReadStates([row], {}, new Map([['opened', true]]))).toEqual([
    { ...row, isRead: true },
  ]);
});

it("keeps the search's state where the cache's has not changed since the search ran", () => {
  const read = email('read-elsewhere', true);
  const notCached = email('not-cached', false);

  const rows = withCachedReadStates(
    [read, notCached],
    { 'read-elsewhere': false },
    new Map([['read-elsewhere', false]])
  );

  expect(rows[0]).toBe(read);
  expect(rows[1]).toBe(notCached);
});

it('keeps following the cache once it moves off the state recorded, even back to it', () => {
  const row = email('stale', true);
  const pages = [{ readStatesAtFetch: { stale: false, other: true } }];

  const opened = forgetChangedReadStates(pages, new Map([['stale', true]]));
  expect(opened).toEqual([{ readStatesAtFetch: { other: true } }]);
  expect(
    withCachedReadStates(
      [row],
      opened?.[0].readStatesAtFetch,
      new Map([['stale', false]])
    )
  ).toEqual([{ ...row, isRead: false }]);
  expect(
    forgetChangedReadStates(pages, new Map([['stale', false]]))
  ).toBeUndefined();
});

it("builds a search's rows once a page, and selects them again only when the cache changes a listed thread's state", async () => {
  // Listeners hear each result as it is made, so every build is counted.
  notifyManager.setScheduler((notify) => notify());
  disposers.push(() => notifyManager.setScheduler(defaultScheduler));
  const cache = fakeCache({ first: true, second: true, third: true });
  const pages = [
    [{ ...emailResult('first'), is_read: false }, emailResult('second')],
    [emailResult('third')],
  ];
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const queryKey = ['search', 'rows'];
  const rows = keepRowsAcrossReadStates((searchPages, states) =>
    searchPages.flatMap((page) =>
      withCachedReadStates(
        page.results.flatMap((result) =>
          result.type === 'email'
            ? [email(result.thread_id, result.is_read)]
            : []
        ),
        page.readStatesAtFetch,
        states
      )
    )
  );
  const options = () => ({
    queryKey,
    queryFn: async ({ pageParam }: { pageParam: number }) => ({
      results: pages[pageParam],
      readStatesAtFetch: await readStatesAtFetch(cache.host, pages[pageParam]),
    }),
    initialPageParam: 0,
    getNextPageParam: (_last: unknown, all: unknown[]) =>
      all.length < pages.length ? all.length : undefined,
    // As solid-query sets it for every query.
    structuralSharing: false,
    select: (data: InfiniteData<SearchPageWithStates, number>) =>
      rows.rows(data.pages),
  });
  const observer = new InfiniteQueryObserver(client, options());
  const [listed, setListed] = createSignal<EmailEntity[]>();
  const [dataUpdatedAt, setDataUpdatedAt] = createSignal(0);
  const [states, setStates] = createSignal(NO_SEARCH_READ_STATES);
  const built: EmailEntity[][] = [];
  let selectedAgain = 0;
  disposers.push(
    observer.subscribe((result) => {
      setDataUpdatedAt(result.dataUpdatedAt);
      if (!result.data || result.data === built.at(-1)) return;
      built.push(result.data);
      setListed(result.data);
    }),
    () => client.clear()
  );
  createRoot((dispose) => {
    disposers.push(dispose);
    followSearchReadStates(
      () => cache.host,
      listed,
      (followed) => {
        // As the hook's memos do, before its effect forgets moved states.
        if (rows.follow(followed)) {
          selectedAgain++;
          observer.setOptions(options());
        }
        setStates(followed);
      }
    );
    forgetMovedReadStates(client, () => queryKey, dataUpdatedAt, states);
  });

  await vi.waitFor(() => expect(states().size).toBe(2));
  expect(built).toHaveLength(1);
  expect(selectedAgain).toBe(0);

  await observer.fetchNextPage();
  await vi.waitFor(() => expect(states().size).toBe(3));
  expect(built).toHaveLength(2);
  expect(built[1].map(({ id }) => id)).toEqual(['first', 'second', 'third']);
  expect(selectedAgain).toBe(0);

  cache.readStates.second = false;
  cache.change(['email']);
  await vi.waitFor(() => expect(states().get('second')).toBe(false));
  expect(
    client
      .getQueryData<InfiniteData<SearchPageWithStates>>(queryKey)
      ?.pages.map((page) => page.readStatesAtFetch)
  ).toEqual([{ first: true }, { third: true }]);
  expect(built).toHaveLength(3);
  expect(selectedAgain).toBe(1);
  expect(built[2].map(({ isRead }) => isRead)).toEqual([false, false, true]);

  cache.readStates.first = false;
  cache.change(['email']);
  await vi.waitFor(() =>
    expect(
      client
        .getQueryData<InfiniteData<SearchPageWithStates>>(queryKey)
        ?.pages.map((page) => page.readStatesAtFetch)
    ).toEqual([{}, { third: true }])
  );
  expect(built).toHaveLength(3);
  expect(selectedAgain).toBe(1);
});

type SearchPageWithStates = {
  results: UnifiedSearchResponseItem[];
  readStatesAtFetch: ReadStatesAtFetch | undefined;
};

type Page = { results: string[]; readStatesAtFetch?: ReadStatesAtFetch };

function cachedSearch(pages: Page[]) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const queryKey = ['search', 'guest'];
  const held: Array<() => void> = [];
  let holdNext = false;
  let failNext = false;
  const observer = new InfiniteQueryObserver<
    Page,
    Error,
    InfiniteData<Page, number>,
    string[],
    number
  >(client, {
    queryKey,
    queryFn: async ({ pageParam }) => {
      if (failNext) {
        failNext = false;
        throw new Error('offline');
      }
      if (holdNext) {
        holdNext = false;
        await new Promise<void>((release) => held.push(release));
      }
      return pages[pageParam];
    },
    initialPageParam: 0,
    getNextPageParam: (_last, all) =>
      all.length < pages.length ? all.length : undefined,
  });
  const [dataUpdatedAt, setDataUpdatedAt] = createSignal(0);
  const [states, setStates] = createSignal<SearchReadStates>(
    NO_SEARCH_READ_STATES
  );
  disposers.push(
    observer.subscribe((result) => setDataUpdatedAt(result.dataUpdatedAt)),
    () => client.clear()
  );
  createRoot((dispose) => {
    disposers.push(dispose);
    forgetMovedReadStates(client, () => queryKey, dataUpdatedAt, states);
  });
  return {
    client,
    queryKey,
    observer,
    held,
    setStates,
    holdNextPage: () => {
      holdNext = true;
    },
    failNextFetch: () => {
      failNext = true;
    },
    recorded: () =>
      client
        .getQueryData<InfiniteData<Page>>(queryKey)
        ?.pages.map((page) => page.readStatesAtFetch),
    state: () => client.getQueryState(queryKey),
  };
}

it("drops a cached search's record of a thread the cache has moved off, without making the search look newer", async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  const search = cachedSearch([
    {
      results: ['opened', 'other'],
      readStatesAtFetch: { opened: false, other: true },
    },
  ]);
  await vi.waitFor(() =>
    expect(search.recorded()).toEqual([{ opened: false, other: true }])
  );
  const fetchedAt = search.state()?.dataUpdatedAt;
  vi.setSystemTime(Date.now() + 60_000);

  search.setStates(
    new Map([
      ['opened', true],
      ['other', true],
    ])
  );

  expect(search.recorded()).toEqual([{ other: true }]);
  expect(search.state()?.dataUpdatedAt).toBe(fetchedAt);
});

it('leaves an invalidated search to its refetch', async () => {
  const search = cachedSearch([
    { results: ['opened'], readStatesAtFetch: { opened: false } },
  ]);
  await vi.waitFor(() => expect(search.recorded()).toHaveLength(1));
  await search.client.invalidateQueries({
    queryKey: search.queryKey,
    refetchType: 'none',
  });

  search.setStates(new Map([['opened', true]]));

  expect(search.recorded()).toEqual([{ opened: false }]);
  expect(search.state()?.isInvalidated).toBe(true);
});

it('leaves a search whose refetch failed showing its error', async () => {
  const search = cachedSearch([
    { results: ['opened'], readStatesAtFetch: { opened: false } },
  ]);
  await vi.waitFor(() => expect(search.recorded()).toHaveLength(1));
  search.failNextFetch();
  await search.observer.refetch();
  expect(search.state()?.status).toBe('error');

  search.setStates(new Map([['opened', true]]));

  expect(search.recorded()).toEqual([{ opened: false }]);
  expect(search.state()?.status).toBe('error');
});

it('drops the record again from a page that lands after it was dropped', async () => {
  const search = cachedSearch([
    { results: ['opened'], readStatesAtFetch: { opened: false } },
    { results: ['next'], readStatesAtFetch: {} },
  ]);
  await vi.waitFor(() => expect(search.recorded()).toHaveLength(1));
  search.holdNextPage();
  const nextPage = search.observer.fetchNextPage();
  await vi.waitFor(() => expect(search.held).toHaveLength(1));

  search.setStates(new Map([['opened', true]]));
  expect(search.recorded()).toEqual([{}]);
  for (const release of search.held.splice(0)) release();
  await nextPage;

  await vi.waitFor(() => expect(search.recorded()).toEqual([{}, {}]));
});

it('records the read state the cache holds for the threads a page lists', async () => {
  const cache = fakeCache({ held: true, other: false });

  expect(
    await readStatesAtFetch(cache.host, [
      emailResult('held'),
      emailResult('not-cached'),
    ])
  ).toEqual({ held: true });
  expect(
    await readStatesAtFetch({ ...cache.host, disabled: true }, [
      emailResult('held'),
    ])
  ).toBeUndefined();
  expect(
    await readStatesAtFetch({ ...cache.host, isReady: () => false }, [
      emailResult('held'),
    ])
  ).toBeUndefined();
});

it('does not hold a search the server has answered while the cache is slow', async () => {
  vi.useFakeTimers();
  const cache = fakeCache({ held: true });
  cache.holdNext = true;

  const states = readStatesAtFetch(cache.host, [emailResult('held')]);
  await vi.advanceTimersByTimeAsync(200);

  expect(await states).toBeUndefined();
});

it('keeps the states it last read through a failed read, and drops them once the cache is unavailable', async () => {
  vi.useFakeTimers();
  const cache = fakeCache({ opened: true });
  const search = follow(cache, [email('opened', false)]);
  await vi.advanceTimersByTimeAsync(0);
  expect(search.states()).toEqual(new Map([['opened', true]]));

  cache.failNext = new Error('read timed out');
  cache.change(['email']);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(search.states()).toEqual(new Map([['opened', true]]));

  cache.failNext = new CacheUnavailableError(
    'cache unavailable',
    false,
    undefined,
    'operation'
  );
  cache.change(['email']);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(search.states()).toEqual(new Map());
});

it('follows the cache as a listed thread is opened and marked unread again', async () => {
  const cache = fakeCache({ opened: false });
  const search = follow(cache, [
    email('opened', false),
    email('not-cached', false),
  ]);

  await vi.waitFor(() =>
    expect(search.states()).toEqual(new Map([['opened', false]]))
  );

  cache.readStates.opened = true;
  cache.change(['email']);
  await vi.waitFor(() =>
    expect(search.states()).toEqual(new Map([['opened', true]]))
  );

  cache.readStates.opened = false;
  cache.change(['email']);
  await vi.waitFor(() =>
    expect(search.states()).toEqual(new Map([['opened', false]]))
  );
});

it('keeps the later of two reads when the earlier answers last', async () => {
  vi.useFakeTimers();
  const cache = fakeCache({ opened: false });
  cache.holdNext = true;
  const search = follow(cache, [email('opened', false)]);
  await vi.advanceTimersByTimeAsync(0);

  cache.readStates.opened = true;
  cache.change(['email']);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(search.states()).toEqual(new Map([['opened', true]]));

  for (const release of cache.held.splice(0)) release();
  await vi.advanceTimersByTimeAsync(0);

  expect(search.states()).toEqual(new Map([['opened', true]]));
});

it('does not read again for a change to another kind of entity', async () => {
  vi.useFakeTimers();
  const cache = fakeCache({ opened: false });
  follow(cache, [email('opened', false)]);
  await vi.advanceTimersByTimeAsync(0);
  expect(cache.reads).toHaveLength(1);

  cache.change(['document']);
  await vi.advanceTimersByTimeAsync(1_000);

  expect(cache.reads).toHaveLength(1);
});

it('lets go of the cache once the search lists no threads or the cache goes away', async () => {
  const cache = fakeCache({ opened: false });
  const search = follow(cache, [email('opened', false)]);
  await vi.waitFor(() =>
    expect(search.states()).toEqual(new Map([['opened', false]]))
  );
  expect(cache.listeners.size).toBe(1);

  search.setHost(undefined);
  expect(search.states()).toEqual(new Map());
  expect(cache.listeners.size).toBe(0);

  search.setHost(cache.host);
  await vi.waitFor(() =>
    expect(search.states()).toEqual(new Map([['opened', false]]))
  );
  search.setEntities([]);
  expect(search.states()).toEqual(new Map());
  expect(cache.listeners.size).toBe(0);
});

it.each([300, 600])(
  'reads only the %i threads a search lists, and updates its rows only when one of them changes',
  async (listed) => {
    vi.useFakeTimers();
    const ids = Array.from({ length: listed }, (_, index) => `thread-${index}`);
    const cache = fakeCache(Object.fromEntries(ids.map((id) => [id, true])));
    cache.readStates['not-listed'] = false;
    const search = follow(
      cache,
      ids.map((id) => email(id, true))
    );
    await vi.advanceTimersByTimeAsync(0);

    expect(cache.reads.flat()).toHaveLength(listed);
    expect(search.states().size).toBe(listed);

    const settle = async (buckets: string[]) => {
      const reads = cache.reads.flat().length;
      const updates = search.updates.length;
      cache.change(buckets);
      await vi.advanceTimersByTimeAsync(1_000);
      return {
        keysRead: cache.reads.flat().length - reads,
        updates: search.updates.length - updates,
      };
    };

    expect(await settle(['document'])).toEqual({ keysRead: 0, updates: 0 });
    cache.readStates['not-listed'] = true;
    expect(await settle(['email'])).toEqual({ keysRead: listed, updates: 0 });
    cache.readStates['thread-0'] = false;
    expect(await settle(['email'])).toEqual({ keysRead: listed, updates: 1 });
    expect(search.states().get('thread-0')).toBe(false);
  }
);
