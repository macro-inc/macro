import {
  networkRevalidated,
  networkRevalidationExchange,
  networkRevalidationIncomplete,
  registerNetworkRevalidation,
} from '@graphql-cache/exchange/network-revalidation-exchange';
import { normalizedCacheExchange } from '@graphql-cache/exchange/normalized-cache-exchange';
import type { CacheHost, CacheReadArgs } from '@graphql-cache/host/types';
import { INITIAL_CACHE_REVISION } from '@graphql-cache/protocol';
import {
  createClient,
  createRequest,
  type Exchange,
  makeResult,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { empty, makeSubject, mergeMap, pipe } from 'wonka';
import { createUrqlInfiniteQuery } from './create-urql-infinite-query';
import {
  ARCHIVE,
  disposals,
  disposeAll,
  LIST,
  type Page,
  serve,
  type Variables,
} from './create-urql-infinite-query.test-helpers';
import { InfiniteQueryObserver } from './infinite-query-observer';
import { createPagedNetworkRevalidation } from './paged-network-revalidation';
import { stampSend } from './send-order';

afterEach(() => {
  disposeAll();
  vi.restoreAllMocks();
});

describe('createUrqlInfiniteQuery under the revalidation exchange, across resets and stops', () => {
  /** A server that answers each request when the test says, behind `exchanges`. */
  function answeredByHand(
    exchanges: Exchange[] = [networkRevalidationExchange()]
  ) {
    const sends: {
      operation: Operation;
      answer: ReturnType<typeof makeSubject<OperationResult>>;
    }[] = [];
    const client = createClient({
      url: 'http://test/graphql',
      exchanges: [
        ...exchanges,
        () => (operations$) =>
          pipe(
            operations$,
            mergeMap((operation) => {
              if (operation.kind === 'teardown') return empty;
              const answer = makeSubject<OperationResult>();
              sends.push({ operation, answer });
              return answer.source;
            })
          ),
      ],
    });
    const answer = (index: number, data: unknown) => {
      const send = sends[index];
      send?.answer.next({
        operation: send.operation,
        data,
        stale: false,
        hasNext: false,
      } as OperationResult);
    };
    const fail = (index: number, message: string) => {
      const send = sends[index];
      send?.answer.next(makeResult(send.operation, { errors: [{ message }] }));
    };
    return { client, sends, answer, fail };
  }

  const STALE_FIRST: Page = { values: ['kept', 'removed'], nextCursor: 'next' };
  const FRESH_FIRST: Page = { values: ['kept'], nextCursor: null };

  /**
   * A cache host that is down until `recover`, then answers each page from
   * `cached`: what it held from before the write.
   */
  function recoveringCache(cached: (cursor: string | null) => Page) {
    let disabled = true;
    const host = {
      get disabled() {
        return disabled;
      },
      readQuery: async ({ variables }: CacheReadArgs) =>
        disabled
          ? { kind: 'miss' }
          : {
              kind: 'hit',
              data: { page: cached((variables?.cursor as string) ?? null) },
            },
      writeQuery: async () => ({
        revision: INITIAL_CACHE_REVISION,
        revisionAdvanced: true,
        changed: [],
        affectedOps: [],
        reset: false,
      }),
      onOpsAffected: () => () => {},
      onCacheGenerationChanged: () => () => {},
      onMutationSettled: () => () => {},
      onCacheChanged: () => () => {},
      teardown: async () => {},
      currentRevision: async () => INITIAL_CACHE_REVISION,
      claimNextMutation: async () => undefined,
      clientId: 'revalidation-test-host',
    } as unknown as CacheHost;
    const lifetime = new AbortController();
    onTestFinished(() => lifetime.abort());
    return {
      host,
      exchange: normalizedCacheExchange(host, { signal: lifetime.signal }),
      recover: () => {
        disabled = false;
      },
    };
  }

  // A list on two pages behind the exchange, and a write that removed a row.
  async function mountWrittenList(exchanges?: Exchange[]) {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const server = answeredByHand(exchanges);
    const [enabled, setEnabled] = createSignal(true);
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<
        { page: Page },
        Variables,
        string | null,
        string[]
      >
    >;
    const dispose = createRoot((rootDispose) => {
      const owner = createPagedNetworkRevalidation(() => query, {
        client: () => server.client,
        chain: () => null,
        reads: enabled,
      });
      query = createUrqlInfiniteQuery<
        { page: Page },
        Variables,
        string | null,
        string[]
      >(() => ({
        client: server.client,
        query: LIST,
        initialPageParam: null,
        context: { networkRevalidation: owner() },
        enabled: enabled(),
        variables: (cursor) => ({ cursor }),
        getNextPageParam: (data) => data.page.nextCursor,
        select: ({ pages }) => pages.flatMap((data) => data.page.values),
      }));
      return rootDispose;
    });
    disposals.push(dispose);
    // A cache exchange sends each request after its own read.
    await vi.advanceTimersByTimeAsync(0);
    server.answer(0, { page: STALE_FIRST });
    await vi.advanceTimersByTimeAsync(0);
    const loaded = query.fetchNextPage();
    await vi.advanceTimersByTimeAsync(0);
    server.answer(1, { page: { values: [], nextCursor: null } });
    await loaded;

    const writes: OperationResult[] = [];
    const commit = async () => {
      const index = server.sends.length;
      const subscription = server.client
        .mutation(ARCHIVE, {})
        .subscribe((result) => writes.push(result));
      onTestFinished(() => subscription.unsubscribe());
      await vi.advanceTimersByTimeAsync(0);
      server.answer(index, { archive: true });
      await vi.advanceTimersByTimeAsync(0);
    };
    // Copied, so a snapshot keeps what the list showed then.
    const written = () => ({
      settled: writes.length > 0,
      read: writes.some(networkRevalidated),
      visible: [...(query.data ?? [])],
    });
    return { ...server, query, setEnabled, writes, commit, written };
  }

  it('waits for the first page a refetch after a reset sends before the write reads as read', async () => {
    const list = await mountWrittenList();
    // A refetch begun before the write read the first page and waits for
    // the second; the write's read queues behind it.
    const earlier = list.query.refetch({ requestPolicy: 'network-only' });
    list.answer(2, { page: STALE_FIRST });
    await vi.advanceTimersByTimeAsync(0);
    await list.commit();
    expect(list.sends).toHaveLength(6);

    // The reset cancels both; another refetch reads the first page.
    list.query.resetToInitialPage();
    const later = list.query.refetch({ fresh: true, throwOnError: true });
    await earlier;
    await vi.advanceTimersByTimeAsync(0);
    const seen = {
      sends: list.sends.length,
      variables: list.sends[6]?.operation.variables,
      ...list.written(),
    };
    list.answer(6, { page: FRESH_FIRST });
    await later;
    await vi.advanceTimersByTimeAsync(0);

    expect(seen).toEqual({
      sends: 7,
      variables: { cursor: null },
      settled: false,
      read: false,
      visible: ['kept', 'removed'],
    });
    expect(list.written()).toEqual({
      settled: true,
      read: true,
      visible: ['kept'],
    });
  });

  it('reports the write unread when the first page a reset keeps answers its read with an error', async () => {
    const list = await mountWrittenList();
    await list.commit();
    expect(list.sends[3]?.operation.variables).toEqual({ cursor: null });

    list.query.resetToInitialPage();
    list.fail(3, 'First page unavailable');
    await vi.advanceTimersByTimeAsync(0);

    expect(list.written()).toEqual({
      settled: true,
      read: false,
      visible: ['kept', 'removed'],
    });
  });

  it('waits for the first page a list sends as it resumes after a stop and a reset', async () => {
    const list = await mountWrittenList();
    await list.commit();
    expect(list.sends).toHaveLength(4);

    // The stop cancels the write's read of the first page; resumed, the
    // list sends it again.
    list.setEnabled(false);
    list.query.resetToInitialPage();
    list.setEnabled(true);
    await vi.advanceTimersByTimeAsync(0);
    const seen = {
      sends: list.sends.length,
      variables: list.sends[4]?.operation.variables,
      ...list.written(),
    };
    list.answer(4, { page: FRESH_FIRST });
    await vi.advanceTimersByTimeAsync(0);

    expect(seen).toEqual({
      sends: 5,
      variables: { cursor: null },
      settled: false,
      read: false,
      visible: ['kept', 'removed'],
    });
    expect(list.written()).toEqual({
      settled: true,
      read: true,
      visible: ['kept'],
    });
  });

  it('stops reading again once the write stops waiting', async () => {
    const list = await mountWrittenList();
    const earlier = list.query.refetch({ requestPolicy: 'network-only' });
    list.answer(2, { page: STALE_FIRST });
    await vi.advanceTimersByTimeAsync(0);
    await list.commit();
    expect(list.sends).toHaveLength(6);

    // The reset cancels the write's read queued behind the earlier refetch,
    // and a Load More that never answers holds the list past the wait.
    list.query.resetToInitialPage();
    const loading = list.query.fetchNextPage();
    await earlier;
    await vi.advanceTimersByTimeAsync(15_000);
    const settled = list.written();
    const incomplete = list.writes.map(networkRevalidationIncomplete);

    // Whatever ends that Load More later starts no read for the write.
    list.query.resetToInitialPage();
    await loading;
    await vi.advanceTimersByTimeAsync(0);
    const late = list.sends
      .slice(7)
      .map(({ operation }) => operation.variables);
    for (const index of list.sends.keys()) {
      if (index >= 7) list.answer(index, { page: FRESH_FIRST });
    }
    await vi.advanceTimersByTimeAsync(0);

    expect({ settled, incomplete, late }).toEqual({
      settled: { settled: true, read: false, visible: ['kept', 'removed'] },
      incomplete: [true],
      late: [],
    });
  });

  it('gives up reading again a list that resets as each read starts', async () => {
    const server = answeredByHand();
    let observer!: InfiniteQueryObserver<
      { page: Page },
      Variables,
      string | null
    >;
    const owner = createRoot((dispose) => {
      disposals.push(dispose);
      return createPagedNetworkRevalidation(() => observer.getCurrentResult(), {
        client: () => server.client,
        chain: () => null,
        reads: () => true,
      });
    });
    observer = new InfiniteQueryObserver(server.client, {
      query: LIST,
      initialPageParam: null as string | null,
      context: { networkRevalidation: owner() },
      variables: (cursor: string | null) => ({ cursor }),
      getNextPageParam: (data: { page: Page }) => data.page.nextCursor,
    });
    onTestFinished(() => observer.destroy());
    server.answer(0, { page: STALE_FIRST });
    // A consumer resets the list as it hears each read start. The fuse only
    // keeps a loop that never yields from hanging the test.
    let resets = 0;
    onTestFinished(
      observer.subscribe((result) => {
        if (!result.isRefetching || resets >= 64) return;
        resets += 1;
        observer.resetToInitialPage();
      })
    );

    const timer = new Promise<number>((resolve) => {
      setTimeout(() => resolve(resets), 0);
    });
    const outcome = (async () => {
      try {
        await owner().revalidate({ run: (work) => work() });
        return 'read';
      } catch {
        return 'gave up';
      }
    })();
    const resetsBeforeTimer = await timer;
    for (const index of server.sends.keys()) {
      if (index > 0) server.answer(index, { page: FRESH_FIRST });
    }

    expect({ resetsBeforeTimer, outcome: await outcome }).toEqual({
      resetsBeforeTimer: 3,
      outcome: 'gave up',
    });
  });

  it('starts no read queued behind an earlier refetch once the write stops waiting', async () => {
    const list = await mountWrittenList();
    const earlier = list.query.refetch({ requestPolicy: 'network-only' });
    list.answer(2, { page: STALE_FIRST });
    await vi.advanceTimersByTimeAsync(0);
    await list.commit();
    expect(list.sends).toHaveLength(6);

    // The write's read waits for the earlier refetch, which outlasts the wait.
    await vi.advanceTimersByTimeAsync(15_000);
    const settled = {
      ...list.written(),
      incomplete: list.writes.map(networkRevalidationIncomplete),
    };
    list.answer(5, { page: { values: [], nextCursor: null } });
    await earlier;
    await vi.advanceTimersByTimeAsync(0);
    const late = list.sends
      .slice(6)
      .map(({ operation }) => operation.variables);

    expect({ settled, late }).toEqual({
      settled: {
        settled: true,
        read: false,
        visible: ['kept', 'removed'],
        incomplete: [true],
      },
      late: [],
    });
  });

  it('reads again a list that resumes onto cached pages from before the write', async () => {
    const cache = recoveringCache((cursor) =>
      cursor === null ? STALE_FIRST : { values: [], nextCursor: null }
    );
    const list = await mountWrittenList([
      networkRevalidationExchange(() => cache.host.disabled === true),
      cache.exchange,
    ]);
    await list.commit();
    expect(list.sends).toHaveLength(4);

    // The stop cancels the write's read of the first page. The list resumes
    // on the recovered cache, which holds both pages as they were.
    list.setEnabled(false);
    cache.recover();
    list.setEnabled(true);
    await vi.advanceTimersByTimeAsync(0);
    const seen = {
      sends: list.sends.length,
      variables: list.sends[4]?.operation.variables,
      ...list.written(),
    };
    list.answer(4, { page: FRESH_FIRST });
    await vi.advanceTimersByTimeAsync(0);

    expect(seen).toEqual({
      sends: 5,
      variables: { cursor: null },
      settled: false,
      read: false,
      visible: ['kept', 'removed'],
    });
    expect(list.written()).toEqual({
      settled: true,
      read: true,
      visible: ['kept'],
    });
  });

  it('reads a write whose page keeps its answer through a later failed reply', async () => {
    const cache = recoveringCache(() => STALE_FIRST);
    const list = await mountWrittenList([
      networkRevalidationExchange(),
      cache.exchange,
    ]);
    await list.commit();
    // The write's read of the first page finds a next page.
    list.answer(3, { page: { values: ['kept'], nextCursor: 'next' } });
    await vi.advanceTimersByTimeAsync(0);
    expect(list.sends[4]?.operation.variables).toEqual({ cursor: 'next' });

    // Another reader of the first page asks again, and that reply fails: the
    // page keeps the answer it shows.
    const first = list.sends[3]?.operation;
    if (!first) throw new Error('the first page was not read again');
    // Its own send, as an observer of the page would send it.
    const context = {
      ...first.context,
      requestPolicy: 'network-only' as const,
    };
    stampSend(context);
    const other = list.client
      .executeQuery(createRequest(first.query, first.variables), context)
      .subscribe(() => {});
    onTestFinished(() => other.unsubscribe());
    await vi.advanceTimersByTimeAsync(0);
    list.fail(5, 'Preview unavailable');
    await vi.advanceTimersByTimeAsync(0);
    list.answer(4, { page: { values: [], nextCursor: null } });
    await vi.advanceTimersByTimeAsync(0);

    expect(list.written()).toEqual({
      settled: true,
      read: true,
      visible: ['kept'],
    });
  });

  it('reports a write unread when its list stops reading and resumes before the write settles', async () => {
    const list = await mountWrittenList();
    // Another list holds the write open.
    let finishOther = () => {};
    const otherRead = new Promise<void>((resolve) => {
      finishOther = resolve;
    });
    onTestFinished(
      registerNetworkRevalidation(list.client, {
        gone: () => false,
        active: () => true,
        revalidate: () => otherRead,
      })
    );
    onTestFinished(() => finishOther());
    await list.commit();
    expect(list.sends).toHaveLength(4);

    list.setEnabled(false);
    await vi.advanceTimersByTimeAsync(0);
    list.setEnabled(true);
    await vi.advanceTimersByTimeAsync(0);
    finishOther();
    await vi.advanceTimersByTimeAsync(0);

    expect({
      ...list.written(),
      incomplete: list.writes.map(networkRevalidationIncomplete),
    }).toEqual({
      settled: true,
      read: false,
      visible: ['kept', 'removed'],
      incomplete: [true],
    });
  });

  it('leaves a page the list moved away from to its other reader', async () => {
    const server = serve(['a', 'b', 'c', 'd', 'e']);
    await createRoot(async (dispose) => {
      disposals.push(dispose);
      const [filter, setFilter] = createSignal('all');
      const networkRevalidation = createPagedNetworkRevalidation(() => query, {
        client: () => server.client,
        chain: filter,
        reads: () => true,
      });
      const query = createUrqlInfiniteQuery(() => ({
        client: server.client,
        query: LIST,
        initialPageParam: null as string | null,
        context: { networkRevalidation: networkRevalidation() },
        variables: (cursor: string | null) => ({ cursor, filter: filter() }),
        getNextPageParam: (data: { page: Page }) => data.page.nextCursor,
        select: ({ pages }: { pages: { page: Page }[] }) =>
          pages.flatMap((data) => data.page.values),
      }));
      await vi.waitFor(() => expect(query.data).toEqual(['a', 'b']));
      // Another reader keeps the list's first page mounted.
      const other: unknown[] = [];
      const reader = server.client
        .query(LIST, { cursor: null, filter: 'all' })
        .subscribe((result) => other.push(result.data));
      await vi.waitFor(() => expect(other).toHaveLength(1));
      setFilter('mine');
      await vi.waitFor(() => expect(server.reads).toHaveLength(3));
      server.reads.length = 0;

      await server.client.mutation(ARCHIVE, {}).toPromise();

      // The list reads its new chain; the page it left is re-sent.
      expect(server.reads).toEqual([null, null]);
      expect(other.at(-1)).toEqual({
        page: { values: ['b', 'c'], nextCursor: 'c' },
      });
      reader.unsubscribe();
    });
  });

  it('keeps a paused list from reading the network after a write', async () => {
    const server = serve(['a', 'b', 'c']);
    await createRoot(async (dispose) => {
      disposals.push(dispose);
      const [paused, setPaused] = createSignal(false);
      const before = vi.fn();
      const networkRevalidation = createPagedNetworkRevalidation(() => query, {
        client: () => server.client,
        chain: () => null,
        reads: () => !paused(),
        before,
      });
      const query = createUrqlInfiniteQuery(() => ({
        client: server.client,
        query: LIST,
        initialPageParam: null as string | null,
        context: { networkRevalidation: networkRevalidation() },
        requestPolicy: paused() ? 'cache-only' : 'cache-and-network',
        variables: (cursor: string | null) => ({ cursor }),
        getNextPageParam: (data: { page: Page }) => data.page.nextCursor,
        select: ({ pages }: { pages: { page: Page }[] }) =>
          pages.flatMap((data) => data.page.values),
      }));
      await vi.waitFor(() => expect(query.data).toEqual(['a', 'b']));
      setPaused(true);
      server.reads.length = 0;
      // A reader sharing its page key would otherwise have it read the
      // network through this owner.
      expect(networkRevalidation().active()).toBe(false);

      await server.client.mutation(ARCHIVE, {}).toPromise();

      expect(server.reads).toEqual([]);
      expect(before).not.toHaveBeenCalled();
    });
  });

  it('reads a list whose requests urql joined onto another list', async () => {
    const server = serve(['a', 'b', 'c', 'd', 'e']);
    await createRoot(async (dispose) => {
      disposals.push(dispose);
      const mountList = () => {
        const networkRevalidation = createPagedNetworkRevalidation(
          () => query,
          {
            client: () => server.client,
            chain: () => null,
            reads: () => true,
          }
        );
        const query = createUrqlInfiniteQuery(() => ({
          client: server.client,
          query: LIST,
          initialPageParam: null as string | null,
          context: { networkRevalidation: networkRevalidation() },
          variables: (cursor: string | null) => ({ cursor }),
          getNextPageParam: (data: { page: Page }) => data.page.nextCursor,
          select: ({ pages }: { pages: { page: Page }[] }) =>
            pages.flatMap((data) => data.page.values),
        }));
        return query;
      };
      // Mounted together, the second list's pages join the first's requests,
      // so its operations (and its owner) never reach the exchange.
      const lists = [mountList(), mountList()];
      for (const list of lists) {
        await vi.waitFor(() => expect(list.data).toEqual(['a', 'b']));
      }
      await Promise.all(lists.map((list) => list.fetchNextPage()));
      for (const list of lists) expect(list.data).toEqual(['a', 'b', 'c', 'd']);

      await server.client.mutation(ARCHIVE, {}).toPromise();

      for (const list of lists) expect(list.data).toEqual(['b', 'c', 'd', 'e']);
    });
  });

  it('never lets a refetch that throws join one that keeps its failures', async () => {
    const server = serve(['a', 'b', 'c']);
    await createRoot(async (dispose) => {
      disposals.push(dispose);
      const query = createUrqlInfiniteQuery(() => ({
        client: server.client,
        query: LIST,
        initialPageParam: null as string | null,
        variables: (cursor: string | null) => ({ cursor }),
        getNextPageParam: (data: { page: Page }) => data.page.nextCursor,
        select: ({ pages }: { pages: { page: Page }[] }) =>
          pages.flatMap((data) => data.page.values),
      }));
      await vi.waitFor(() => expect(query.data).toEqual(['a', 'b']));
      server.reads.length = 0;

      const loose = query.refetch({ requestPolicy: 'network-only' });
      const strict = query.refetch({
        requestPolicy: 'network-only',
        throwOnError: true,
      });
      const looseAgain = query.refetch({ requestPolicy: 'network-only' });
      await Promise.all([loose, strict, looseAgain]);

      // The strict caller reads after the loose one; a loose caller joins.
      expect(server.reads).toEqual([null, null]);
    });
  });
});
