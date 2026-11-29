import {
  type NormalizedCacheResultMetadata,
  withResultMetadata,
} from '@graphql-cache/exchange/cache-result-metadata';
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
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
import {
  type Client,
  CombinedError,
  createClient,
  createRequest,
  type Exchange,
  type GraphQLRequest,
  gql,
  makeResult,
  type Operation,
  type OperationContext,
  type OperationResult,
} from '@urql/core';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import {
  empty,
  fromPromise,
  fromValue,
  makeSubject,
  mergeMap,
  onEnd,
  pipe,
} from 'wonka';
import { createUrqlInfiniteQuery } from './create-urql-infinite-query';
import { InfiniteQueryObserver } from './infinite-query-observer';
import { createPagedNetworkRevalidation } from './paged-network-revalidation';
import { lastSendOrder, sendOrderOf, stampSend } from './send-order';
import { TRACE_PARENT_CONTEXT_KEY } from './trace-parent-exchange';

type Page = {
  values: string[];
  nextCursor: string | null;
};
type Variables = { cursor: string | null };

type FakeExecution = {
  variables: Variables;
  context: Partial<OperationContext>;
  next(data: Page): void;
  fail(error: CombinedError): void;
  /**
   * A reply with no data and no error, one part of a streamed reply, or a
   * reply marked stale, from where the cache exchange says it came.
   */
  reply(
    data: Page | null,
    part?: {
      hasNext?: boolean;
      stale?: boolean;
      source?: NormalizedCacheResultMetadata['source'];
    }
  ): void;
  /** Ends the request with no result. */
  complete(): void;
  readonly unsubscribed: boolean;
};

function makeFakeClient(): {
  client: Client;
  executions: FakeExecution[];
  /** Resolves once `count` requests went out. */
  executed(count: number): Promise<void>;
} {
  const executions: FakeExecution[] = [];
  const waiting: Array<{ count: number; resolve: () => void }> = [];
  const execute = (
    request: GraphQLRequest<Page, Variables>,
    context: Partial<OperationContext>
  ) => {
    const subject = makeSubject<OperationResult<Page, Variables>>();
    let unsubscribed = false;
    const operation = {
      kind: 'query',
      context,
    } as Operation<Page, Variables>;
    executions.push({
      variables: request.variables,
      context,
      next: (data) =>
        subject.next({ operation, data } as OperationResult<Page, Variables>),
      fail: (error) =>
        subject.next({ operation, error } as OperationResult<Page, Variables>),
      reply: (data, part) => {
        const result = {
          operation,
          data,
          hasNext: part?.hasNext ?? false,
          stale: part?.stale ?? false,
        } as OperationResult<Page, Variables>;
        subject.next(
          part?.source
            ? (withResultMetadata(result, {
                source: part.source,
              }) as OperationResult<Page, Variables>)
            : result
        );
      },
      complete: () => subject.complete(),
      get unsubscribed() {
        return unsubscribed;
      },
    });
    for (const waiter of waiting)
      if (executions.length >= waiter.count) waiter.resolve();
    return pipe(
      subject.source,
      onEnd(() => {
        unsubscribed = true;
      })
    );
  };

  return {
    executions,
    executed: (count) =>
      new Promise<void>((resolve) => {
        if (executions.length >= count) resolve();
        else waiting.push({ count, resolve });
      }),
    client: {
      executeQuery: execute,
    } as unknown as Client,
  };
}

const DOCUMENT = gql`
  query Page($cursor: String) {
    page(cursor: $cursor)
  }
`;

const disposals: Array<() => void> = [];
afterEach(() => {
  for (const dispose of disposals.splice(0)) dispose();
  vi.restoreAllMocks();
});

describe('createUrqlInfiniteQuery', () => {
  it('reselects when a live page changes without another result emission', () => {
    const fake = makeFakeClient();
    const [page, setPage] = createStore<Page>({
      values: ['a'],
      nextCursor: 'next',
    });
    createRoot((dispose) => {
      disposals.push(dispose);
      const query = createUrqlInfiniteQuery(() => ({
        client: fake.client,
        query: DOCUMENT,
        initialPageParam: null as string | null,
        variables: (cursor: string | null) => ({ cursor }),
        getNextPageParam: (page: Page) => page.nextCursor,
        select: ({ pages }: { pages: Page[] }) =>
          pages.flatMap((page) =>
            page.nextCursor === 'next' ? page.values : []
          ),
      }));
      fake.executions[0].next(page);
      expect(query.data).toEqual(['a']);
      setPage('nextCursor', null);
      expect(query.data).toEqual([]);
      setPage('nextCursor', 'next');
      expect(query.data).toEqual(['a']);
      expect(fake.executions).toHaveLength(1);
    });
  });

  it('caches immutable observer results between emissions', () => {
    const fake = makeFakeClient();
    let selectCalls = 0;
    const observer = new InfiniteQueryObserver<
      Page,
      Variables,
      string | null,
      string[]
    >(fake.client, {
      query: DOCUMENT,
      initialPageParam: null,
      variables: (cursor) => ({ cursor }),
      getNextPageParam: (lastPage) => lastPage.nextCursor,
      select: ({ pages }) => {
        selectCalls += 1;
        return pages.flatMap((page) => page.values);
      },
    });

    const initial = observer.getCurrentResult();
    expect(observer.getCurrentResult()).toBe(initial);

    fake.executions[0]?.next({ values: ['first'], nextCursor: null });

    const updated = observer.getCurrentResult();
    expect(updated).not.toBe(initial);
    expect(observer.getCurrentResult()).toBe(updated);
    expect(selectCalls).toBe(1);

    const page = { values: ['same'], nextCursor: null };
    fake.executions[0]?.next(page);
    const selected = observer.getCurrentResult().data;
    expect(selectCalls).toBe(2);

    fake.executions[0]?.next(page);
    expect(observer.getCurrentResult().data).toBe(selected);
    expect(selectCalls).toBe(2);

    fake.executions[0]?.next({ ...page });
    expect(selectCalls).toBe(3);

    observer.destroy();
  });

  it.each([
    ['no data', 'null'],
    ['part of a stream that ends', 'partial'],
    ['rows marked stale and no fresh reply after them', 'stale'],
  ] as const)(
    'counts a reply with %s as no read of its send',
    async (_reply, shape) => {
      const fake = makeFakeClient();
      const observer = new InfiniteQueryObserver<
        Page,
        Variables,
        string | null
      >(fake.client, {
        query: DOCUMENT,
        initialPageParam: null,
        variables: (cursor) => ({ cursor }),
        getNextPageParam: (lastPage) => lastPage.nextCursor,
      });
      disposals.push(() => observer.destroy());
      fake.executions[0]?.next({ values: ['before'], nextCursor: null });
      const cutoff = lastSendOrder();

      const read = observer.refetch();
      const reply = fake.executions[1];
      if (shape === 'null') reply?.reply(null);
      else {
        reply?.reply(
          { values: ['part'], nextCursor: null },
          shape === 'partial' ? { hasNext: true } : { stale: true }
        );
        reply?.complete();
      }
      await read;

      // The page shows no whole answer to the send after the cutoff.
      await expect(observer.readSince(cutoff)).resolves.toBe('unread');
    }
  );

  it.each(['normalized-cache-hit', 'affected-cache-reread'] as const)(
    'counts no read once a %s marked stale replaces the answer of the same send',
    async (source) => {
      const fake = makeFakeClient();
      const observer = new InfiniteQueryObserver<
        Page,
        Variables,
        string | null
      >(fake.client, {
        query: DOCUMENT,
        initialPageParam: null,
        variables: (cursor) => ({ cursor }),
        getNextPageParam: (lastPage) => lastPage.nextCursor,
      });
      disposals.push(() => observer.destroy());
      fake.executions[0]?.next({ values: ['before'], nextCursor: null });
      const cutoff = lastSendOrder();

      const read = observer.refetch();
      const reply = fake.executions[1];
      reply?.next({ values: ['after'], nextCursor: null });
      await read;
      // A re-executed operation keeps its send's order; the cache answers it
      // with older rows, and the request ends without a fresh reply.
      reply?.reply(
        { values: ['before'], nextCursor: null },
        { stale: true, source }
      );
      reply?.complete();

      expect(observer.getCurrentResult().data?.pages[0]?.values).toEqual([
        'before',
      ]);
      await expect(observer.readSince(cutoff)).resolves.toBe('unread');
    }
  );

  it('reselects unchanged pages when the selector changes', () => {
    const fake = makeFakeClient();
    const firstSelect = ({ pages }: { pages: Page[] }) =>
      pages.flatMap((page) => page.values);
    const observer = new InfiniteQueryObserver<
      Page,
      Variables,
      string | null,
      string[]
    >(fake.client, {
      query: DOCUMENT,
      initialPageParam: null,
      variables: (cursor) => ({ cursor }),
      getNextPageParam: (lastPage) => lastPage.nextCursor,
      select: firstSelect,
    });

    fake.executions[0]?.next({ values: ['first'], nextCursor: null });
    const secondSelect = ({ pages }: { pages: Page[] }) =>
      pages.flatMap((page) => page.values.map((value) => `${value}-selected`));
    observer.setOptions(
      {
        query: DOCUMENT,
        initialPageParam: null,
        variables: (cursor) => ({ cursor }),
        getNextPageParam: (lastPage) => lastPage.nextCursor,
        select: secondSelect,
      },
      fake.client
    );

    expect(observer.getCurrentResult().data).toEqual(['first-selected']);
    observer.destroy();
  });

  it('coalesces derivation while setting up the initial page', () => {
    const page = { values: ['cached'], nextCursor: null };
    let selectCalls = 0;
    let paginationCalls = 0;
    const client = {
      executeQuery: (
        _request: GraphQLRequest<Page, Variables>,
        context: Partial<OperationContext>
      ) => {
        const operation = {
          kind: 'query',
          context,
        } as Operation<Page, Variables>;
        return fromValue({ operation, data: page } as OperationResult<
          Page,
          Variables
        >);
      },
    } as unknown as Client;

    const observer = new InfiniteQueryObserver<
      Page,
      Variables,
      string | null,
      string[]
    >(client, {
      query: DOCUMENT,
      initialPageParam: null,
      variables: (cursor) => ({ cursor }),
      getNextPageParam: (lastPage) => {
        paginationCalls += 1;
        return lastPage.nextCursor;
      },
      select: ({ pages }) => {
        selectCalls += 1;
        return pages.flatMap((currentPage) => currentPage.values);
      },
    });

    expect(observer.getCurrentResult().data).toEqual(['cached']);
    expect(selectCalls).toBe(1);
    expect(paginationCalls).toBe(1);
    observer.destroy();
  });

  it('appends continuation pages while keeping loaded pages live', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    expect(fake.executions).toHaveLength(1);
    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });
    expect(query.data).toEqual(['first']);
    expect(query.hasNextPage).toBe(true);

    const nextPage = query.fetchNextPage();
    expect(fake.executions).toHaveLength(2);
    expect(fake.executions[1]?.variables).toEqual({ cursor: 'cursor-1' });
    fake.executions[1]?.next({ values: ['second'], nextCursor: null });
    await nextPage;

    expect(query.data).toEqual(['first', 'second']);
    expect(query.hasNextPage).toBe(false);

    fake.executions[0]?.next({
      values: ['first-updated'],
      nextCursor: 'cursor-1',
    });
    expect(query.data).toEqual(['first-updated', 'second']);
    expect(fake.executions[0]?.unsubscribed).toBe(false);
  });

  it('does not traverse retained page data on resets and option changes', () => {
    const fake = makeFakeClient();
    const [enabled, setEnabled] = createSignal(true);
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null>(() => ({
        query: DOCUMENT,
        client: fake.client,
        enabled: enabled(),
        initialPageParam: null,
        variables: (cursor) => ({ cursor }),
        getNextPageParam: (lastPage) => lastPage.nextCursor,
      }));
      return rootDispose;
    });
    disposals.push(dispose);
    const page = { values: ['first'], nextCursor: null };
    fake.executions[0]?.next(page);
    const firstData = query.data;
    const descriptors = vi.spyOn(Object, 'getOwnPropertyDescriptors');

    query.resetToInitialPage();
    setEnabled(false);

    expect(query.isEnabled).toBe(false);
    expect(query.data).toBe(firstData);
    expect(fake.executions[0]?.unsubscribed).toBe(true);
    expect(descriptors).not.toHaveBeenCalledWith(page);
  });

  it('resets to the live initial page before refetching', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });
    const nextPage = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['second'], nextCursor: null });
    await nextPage;

    query.resetToInitialPage();

    expect(query.data).toEqual(['first']);
    expect(query.hasNextPage).toBe(true);
    expect(fake.executions[0]?.unsubscribed).toBe(false);
    expect(fake.executions[1]?.unsubscribed).toBe(true);

    const refetch = query.refetch();
    expect(fake.executions).toHaveLength(3);
    expect(fake.executions[2]?.variables).toEqual({ cursor: null });
    fake.executions[2]?.next({
      values: ['first-refreshed'],
      nextCursor: null,
    });
    await refetch;

    expect(query.data).toEqual(['first-refreshed']);
    expect(fake.executions).toHaveLength(3);
  });

  it('keeps loaded pages mounted while a refetch rebuilds the cursor chain', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });
    const nextPage = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['second'], nextCursor: null });
    await nextPage;
    expect(query.data).toEqual(['first', 'second']);

    const refetch = query.refetch();
    expect(fake.executions).toHaveLength(3);
    fake.executions[2]?.next({
      values: ['first-refreshed'],
      nextCursor: 'cursor-2',
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'cursor-2' });
    expect(query.data).toEqual(['first-refreshed', 'second']);
    expect(fake.executions[1]?.unsubscribed).toBe(false);

    fake.executions[3]?.next({
      values: ['second-refreshed'],
      nextCursor: null,
    });
    await refetch;

    expect(query.data).toEqual(['first-refreshed', 'second-refreshed']);
    expect(fake.executions[1]?.unsubscribed).toBe(true);
    expect(query.hasNextPage).toBe(false);
  });

  it('keeps the stale page and reports the error when a replacement page fails', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });
    const nextPage = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['second'], nextCursor: null });
    await nextPage;

    const refetch = query.refetch();
    fake.executions[2]?.next({
      values: ['first-refreshed'],
      nextCursor: 'cursor-2',
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    const offline = new CombinedError({ networkError: new Error('offline') });
    fake.executions[3]?.fail(offline);
    await refetch;

    expect(query.data).toEqual(['first-refreshed', 'second']);
    expect(query.error).toBe(offline);
    expect(fake.executions[1]?.unsubscribed).toBe(false);
    expect(fake.executions[3]?.unsubscribed).toBe(true);

    const retry = query.refetch();
    fake.executions[4]?.next({
      values: ['first-refreshed'],
      nextCursor: 'cursor-2',
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(6));
    fake.executions[5]?.next({
      values: ['second-refreshed'],
      nextCursor: null,
    });
    await retry;
    expect(query.error).toBeNull();
    expect(query.data).toEqual(['first-refreshed', 'second-refreshed']);
  });

  it('reports the error when a strict refetch loses a replacement page', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });
    const nextPage = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['second'], nextCursor: null });
    await nextPage;

    const refetch = query.refetch({ throwOnError: true });
    fake.executions[2]?.next({
      values: ['first-refreshed'],
      nextCursor: 'cursor-2',
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    const offline = new CombinedError({ networkError: new Error('offline') });
    fake.executions[3]?.fail(offline);

    await expect(refetch).rejects.toBe(offline);
    expect(query.data).toEqual(['first-refreshed', 'second']);
    expect(query.error).toBe(offline);
    expect(fake.executions[3]?.unsubscribed).toBe(true);
  });

  it('keeps a failed strict refetch from failing the actions that wait on it', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);
    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });

    // A background reread after a write, then the user's own actions.
    const strict = query.refetch({ throwOnError: true });
    const joined = query.refetch();
    const loadMore = query.fetchNextPage();
    const offline = new CombinedError({ networkError: new Error('offline') });
    fake.executions[1]?.fail(offline);

    await expect(strict).rejects.toBe(offline);
    await expect(joined).resolves.toBeDefined();
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    expect(fake.executions[2]?.variables).toEqual({ cursor: 'cursor-1' });
    fake.executions[2]?.next({ values: ['second'], nextCursor: null });
    await expect(loadMore).resolves.toBeDefined();
    expect(query.data).toEqual(['first', 'second']);
  });

  it('releases a pending replacement page as soon as the refetch is cancelled', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });
    const nextPage = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['second'], nextCursor: null });
    await nextPage;

    const refetch = query.refetch();
    fake.executions[2]?.next({
      values: ['first-refreshed'],
      nextCursor: 'cursor-2',
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.unsubscribed).toBe(false);

    query.resetToInitialPage();
    expect(fake.executions[3]?.unsubscribed).toBe(true);
    await refetch;
    expect(query.data).toEqual(['first-refreshed']);
    expect(fake.executions).toHaveLength(4);
  });

  it('sends nothing when a consumer disposes the query as its refetch starts', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);
    fake.executions[0]?.next({ values: ['first'], nextCursor: null });
    // The consumer drops the list while it hears the refetch start.
    disposals.push(
      createRoot((stop) => {
        createComputed(() => {
          if (query.isRefetching) dispose();
        });
        return stop;
      })
    );

    const refetching = query.refetch();
    // A page sent anyway would hold the refetch open until it is answered.
    const orphan = fake.executions[1];
    orphan?.next({ values: ['first'], nextCursor: null });
    await refetching;

    expect({
      sends: fake.executions.length,
      subscribed: orphan !== undefined && !orphan.unsubscribed,
    }).toEqual({ sends: 1, subscribed: false });
  });

  it('sends nothing for a fresh refetch queued behind one a stop cancelled', async () => {
    const fake = makeFakeClient();
    const [enabled, setEnabled] = createSignal(true);
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          enabled: enabled(),
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);
    fake.executions[0]?.next({ values: ['first'], nextCursor: null });

    const earlier = query.refetch();
    const queued = query.refetch({
      fresh: true,
      requestPolicy: 'network-only',
    });
    expect(fake.executions).toHaveLength(2);
    // A stop cancels both; the reader that resumes at once reads again.
    setEnabled(false);
    setEnabled(true);
    expect(fake.executions).toHaveLength(3);
    await Promise.resolve();
    fake.executions[2]?.next({ values: ['first'], nextCursor: null });
    await earlier;
    // The queued refetch ends on the resumed read, or sends a read of its own.
    await Promise.race([queued, fake.executed(4)]);
    const seen = {
      sends: fake.executions.length,
      resumedSubscribed: fake.executions[2]?.unsubscribed === false,
    };
    // Answers a read the queued refetch sent anyway, so it ends.
    fake.executions[3]?.next({ values: ['first'], nextCursor: null });
    await queued;

    expect(seen).toEqual({ sends: 3, resumedSubscribed: true });
  });

  it('numbers each send, and says the latest', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);
    const orderOf = (index: number) =>
      sendOrderOf({ context: fake.executions[index]?.context } as Operation);

    const first = orderOf(0);
    expect(first).toBe(lastSendOrder());
    expect(query.lastSendOrder).toBe(first);
    fake.executions[0]?.next({ values: ['first'], nextCursor: 'next' });
    const before = lastSendOrder();
    const more = query.fetchNextPage();
    expect(orderOf(1)).toBeGreaterThan(before);
    expect(query.lastSendOrder).toBe(orderOf(1));
    fake.executions[1]?.next({ values: ['second'], nextCursor: null });
    await more;
    // A refetch sends again from the first page; each send gets a number.
    const refetching = query.refetch();
    expect(orderOf(2)).toBeGreaterThan(orderOf(1) ?? 0);
    fake.executions[2]?.next({ values: ['first'], nextCursor: 'next' });
    await fake.executed(4);
    expect(orderOf(3)).toBeGreaterThan(orderOf(2) ?? 0);
    expect(query.lastSendOrder).toBe(orderOf(3));
    fake.executions[3]?.next({ values: ['second'], nextCursor: null });
    // It says the latest send as it began: every send of its own is later.
    expect((await refetching).refetchFrom).toBe(orderOf(1));
    // Dropping the page that sent last leaves the latest send as it was.
    query.resetToInitialPage();
    expect(query.lastSendOrder).toBe(orderOf(3));
  });

  it('counts the send of a replacement page, kept or discarded', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);
    const orderOf = (index: number) =>
      sendOrderOf({ context: fake.executions[index]?.context } as Operation);

    fake.executions[0]?.next({ values: ['first'], nextCursor: 'old' });
    const more = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['second'], nextCursor: null });
    await more;
    const refetching = query.refetch();
    // The first page now points elsewhere: the next one is fetched apart
    // before it replaces the page that is there.
    fake.executions[2]?.next({ values: ['first'], nextCursor: 'moved' });
    await fake.executed(4);
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'moved' });
    expect(query.lastSendOrder).toBe(orderOf(3));
    // It ends with nothing, so the list keeps the page it had.
    fake.executions[3]?.complete();
    await refetching;
    expect(query.data).toEqual(['first', 'second']);
    expect(query.lastSendOrder).toBe(orderOf(3));
  });

  it('disables page subscriptions and re-enables them', () => {
    const fake = makeFakeClient();
    const [enabled, setEnabled] = createSignal(true);
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          enabled: enabled(),
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: null });
    setEnabled(false);

    expect(query.isEnabled).toBe(false);
    expect(query.data).toEqual(['first']);
    expect(fake.executions[0]?.unsubscribed).toBe(true);

    setEnabled(true);

    expect(query.isEnabled).toBe(true);
    expect(query.data).toEqual(['first']);
    expect(fake.executions).toHaveLength(2);
  });

  it('keeps its pages and asks for nothing while it has no variables', async () => {
    const fake = makeFakeClient();
    const [ready, setReady] = createSignal(true);
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => {
          const common = {
            query: DOCUMENT,
            client: fake.client,
            initialPageParam: null,
            getNextPageParam: (lastPage: Page) => lastPage.nextCursor,
            select: ({ pages }: { pages: Page[] }) =>
              pages.flatMap((page) => page.values),
          };
          return ready()
            ? { ...common, variables: (cursor: string | null) => ({ cursor }) }
            : { ...common, enabled: false };
        }
      );
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });
    setReady(false);

    expect(query.isEnabled).toBe(false);
    expect(query.data).toEqual(['first']);
    await query.fetchNextPage();
    expect(query.isFetchingNextPage).toBe(false);
    expect(fake.executions).toHaveLength(1);

    setReady(true);
    expect(query.isEnabled).toBe(true);
    expect(query.data).toEqual(['first']);
  });

  it('ends a next page whose variables fail to build', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => {
            if (cursor !== null) throw new Error('no input for this page');
            return { cursor };
          },
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });
    await expect(query.fetchNextPage()).rejects.toThrow(
      'no input for this page'
    );
    expect(query.isFetchingNextPage).toBe(false);
    expect(fake.executions).toHaveLength(1);
    expect(query.data).toEqual(['first']);
  });

  it('retains selected data while a changed query loads', () => {
    const fake = makeFakeClient();
    const [initialPageParam, setInitialPageParam] = createSignal<string | null>(
      null
    );
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: initialPageParam(),
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: null });
    expect(query.data).toEqual(['first']);

    setInitialPageParam('replacement');

    expect(fake.executions).toHaveLength(2);
    expect(fake.executions[0]?.unsubscribed).toBe(true);
    expect(query.data).toEqual(['first']);

    fake.executions[1]?.next({ values: ['replacement'], nextCursor: null });
    expect(query.data).toEqual(['replacement']);
  });

  it('exposes selector failures without interrupting page delivery', () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: () => {
            throw new Error('selector failed');
          },
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    expect(() =>
      fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' })
    ).not.toThrow();
    expect(query.error?.networkError?.message).toBe('selector failed');
    expect(query.isError).toBe(true);
    expect(query.hasNextPage).toBe(false);
  });

  it('exposes pagination callback failures without interrupting delivery', () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    const dispose = createRoot((rootDispose) => {
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          variables: (cursor) => ({ cursor }),
          getNextPageParam: () => {
            throw new Error('pagination failed');
          },
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);

    expect(() =>
      fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' })
    ).not.toThrow();
    expect(query.data).toEqual(['first']);
    expect(query.error?.networkError?.message).toBe('pagination failed');
    expect(query.isError).toBe(true);
    expect(query.hasNextPage).toBe(false);
  });
});

describe('createUrqlInfiniteQuery under the revalidation exchange', () => {
  const LIST = gql`
    query List($cursor: String) {
      page(cursor: $cursor)
    }
  `;
  const ARCHIVE = gql`
    mutation Archive {
      archive
    }
  `;

  /** A server listing `rows` two at a time, after the row named by a cursor. */
  function serve(
    rows: string[],
    {
      failReadsAfterWrite = false,
      onRead,
    }: {
      failReadsAfterWrite?: boolean;
      onRead?: (operation: Operation) => void;
    } = {}
  ) {
    const reads: (string | null)[] = [];
    let written = false;
    const client = createClient({
      url: 'http://test/graphql',
      exchanges: [
        networkRevalidationExchange(),
        () => (operations$) =>
          pipe(
            operations$,
            mergeMap((operation) => {
              if (operation.kind === 'teardown') return empty;
              if (operation.kind === 'mutation') {
                rows.shift();
                written = true;
              }
              if (operation.kind === 'query' && failReadsAfterWrite && written)
                return fromPromise(
                  Promise.resolve({
                    operation,
                    error: new CombinedError({
                      networkError: new Error('offline'),
                    }),
                    stale: false,
                    hasNext: false,
                  } as OperationResult)
                );
              const cursor: string | null = operation.variables?.cursor ?? null;
              if (operation.kind === 'query') {
                reads.push(cursor);
                onRead?.(operation);
              }
              const start = cursor === null ? 0 : rows.indexOf(cursor) + 1;
              const values = rows.slice(start, start + 2);
              const data =
                operation.kind === 'mutation'
                  ? { archive: true }
                  : {
                      page: {
                        values,
                        nextCursor:
                          start + 2 < rows.length ? values.at(-1) : null,
                      },
                    };
              return fromPromise(
                Promise.resolve({
                  operation,
                  data,
                  stale: false,
                  hasNext: false,
                } as OperationResult)
              );
            })
          ),
      ],
    });
    return { client, reads };
  }

  it('reads a scrolled list again in cursor order after a write', async () => {
    const server = serve(['a', 'b', 'c', 'd', 'e']);
    await createRoot(async (dispose) => {
      disposals.push(dispose);
      // As a Soup list does: its pages are read again through its own chain.
      const networkRevalidation = createPagedNetworkRevalidation(() => query, {
        client: () => server.client,
        chain: () => null,
        reads: () => true,
      });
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
      await vi.waitFor(() => expect(query.data).toEqual(['a', 'b']));
      await query.fetchNextPage();
      expect(query.data).toEqual(['a', 'b', 'c', 'd']);
      server.reads.length = 0;

      // Removing the first row moves the page boundary from b to c.
      await server.client.mutation(ARCHIVE, {}).toPromise();

      // Re-sending page 2 after b would show c twice.
      expect(query.data).toEqual(['b', 'c', 'd', 'e']);
      expect(server.reads).toEqual([null, 'c']);
    });
  });

  it("sends every page it reads again after a write in the write's trace", async () => {
    let trace = 'none';
    const sentIn: string[] = [];
    const reread = {
      setAttr: () => {},
      run: <T,>(work: () => T) => {
        trace = 'reread';
        try {
          return work();
        } finally {
          trace = 'none';
        }
      },
    } as unknown as Span;
    const original = Telemetry.span.bind(Telemetry);
    // Only the exchange's reread span is faked; the queries keep their own.
    const span = vi
      .spyOn(Telemetry, 'span')
      .mockImplementation(((...args: Parameters<typeof Telemetry.span>) =>
        args[0] === 'graphql.mutation.network_revalidation'
          ? (args.at(-1) as (span: Span) => unknown)(reread)
          : original(...args)) as typeof Telemetry.span);
    onTestFinished(() => span.mockRestore());
    const server = serve(['a', 'b', 'c', 'd', 'e'], {
      // As the trace exchange's fetch does when it sends.
      onRead: (operation) => {
        const parent: TraceContext | undefined =
          operation.context[TRACE_PARENT_CONTEXT_KEY];
        sentIn.push(parent ? parent.run(() => trace) : trace);
      },
    });
    await createRoot(async (dispose) => {
      disposals.push(dispose);
      const networkRevalidation = createPagedNetworkRevalidation(() => query, {
        client: () => server.client,
        chain: () => null,
        reads: () => true,
      });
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
      await vi.waitFor(() => expect(query.data).toEqual(['a', 'b']));
      await query.fetchNextPage();
      sentIn.length = 0;

      await server.client.mutation(ARCHIVE, {}).toPromise();
      // Page 2 is sent after page 1's await, outside the span's own run.
      expect(sentIn).toEqual(['reread', 'reread']);

      // A later read of the same pages is not part of the write.
      await query.refetch({ requestPolicy: 'network-only' });
      expect(sentIn).toEqual(['reread', 'reread', 'none', 'none']);
    });
  });

  it('does not report a write as read again when the list read fails', async () => {
    const server = serve(['a', 'b', 'c'], { failReadsAfterWrite: true });
    await createRoot(async (dispose) => {
      disposals.push(dispose);
      const networkRevalidation = createPagedNetworkRevalidation(() => query, {
        client: () => server.client,
        chain: () => null,
        reads: () => true,
      });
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
      await vi.waitFor(() => expect(query.data).toEqual(['a', 'b']));

      const result = await server.client.mutation(ARCHIVE, {}).toPromise();

      // A caller that would read the list itself must still do so.
      expect(result.data).toEqual({ archive: true });
      expect(networkRevalidated(result)).toBe(false);
    });
  });

  it('reads both copies of a list mounted twice', async () => {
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
      const lists = [mountList(), mountList()];
      for (const list of lists) {
        await vi.waitFor(() => expect(list.data).toEqual(['a', 'b']));
        await list.fetchNextPage();
      }
      expect(lists[1].data).toEqual(['a', 'b', 'c', 'd']);

      await server.client.mutation(ARCHIVE, {}).toPromise();

      // Each list re-reads its own chain, though they share page keys.
      for (const list of lists) expect(list.data).toEqual(['b', 'c', 'd', 'e']);
    });
  });

  it('reads again after a refetch that started before the write', async () => {
    const server = serve(['a', 'b', 'c', 'd', 'e']);
    await createRoot(async (dispose) => {
      disposals.push(dispose);
      const before = vi.fn();
      const networkRevalidation = createPagedNetworkRevalidation(() => query, {
        client: () => server.client,
        chain: () => null,
        reads: () => true,
        before,
      });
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
      await vi.waitFor(() => expect(query.data).toEqual(['a', 'b']));
      await query.fetchNextPage();

      server.reads.length = 0;

      // A refetch reads the first page before the write commits.
      const earlier = query.refetch({ requestPolicy: 'network-only' });
      await server.client.mutation(ARCHIVE, {}).toPromise();
      await earlier;

      expect(query.data).toEqual(['b', 'c', 'd', 'e']);
      // The earlier chain, then the owner's own after it: no third read.
      expect(server.reads).toEqual([null, 'b', null, 'c']);
      expect(before).toHaveBeenCalledOnce();
    });
  });

  // A list on two pages whose owner reads it again after a write.
  function mountRevalidatedList() {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    let owner!: ReturnType<typeof createPagedNetworkRevalidation>;
    const dispose = createRoot((rootDispose) => {
      owner = createPagedNetworkRevalidation(() => query, {
        client: () => fake.client,
        chain: () => null,
        reads: () => true,
      });
      query = createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(
        () => ({
          query: DOCUMENT,
          client: fake.client,
          initialPageParam: null,
          context: { networkRevalidation: owner() },
          variables: (cursor) => ({ cursor }),
          getNextPageParam: (lastPage) => lastPage.nextCursor,
          select: ({ pages }) => pages.flatMap((page) => page.values),
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);
    const revalidate = () => {
      const state = { read: false };
      const done = (async () => {
        await owner().revalidate({ run: (work) => work() });
        state.read = true;
      })();
      return { state, done };
    };
    return { fake, query, revalidate };
  }

  it('reads the first page again when a reset cancels the refetch its read waited on', async () => {
    const { fake, query, revalidate } = mountRevalidatedList();
    fake.executions[0]?.next({ values: ['a', 'removed'], nextCursor: 'b' });
    const more = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['c'], nextCursor: null });
    await more;

    // A refetch begun before the write has read the first page and waits
    // for the second; the write's read queues behind it.
    const earlier = query.refetch({ requestPolicy: 'network-only' });
    fake.executions[2]?.next({ values: ['a', 'removed'], nextCursor: 'b' });
    await fake.executed(4);
    const revalidation = revalidate();

    // The reset keeps the first page as the earlier refetch read it.
    query.resetToInitialPage();
    await earlier;
    // The write's read sends the first page again, or ends on the cancelled one.
    await Promise.race([revalidation.done, fake.executed(5)]);
    const seen = {
      sends: fake.executions.length,
      read: revalidation.state.read,
      cursor: fake.executions[4]?.variables.cursor,
    };
    fake.executions[4]?.next({ values: ['a'], nextCursor: null });
    await revalidation.done;

    expect(seen).toEqual({ sends: 5, read: false, cursor: null });
    expect(query.data).toEqual(['a']);
  });

  it('keeps the answer of a read that went out before a reset', async () => {
    const { fake, query, revalidate } = mountRevalidatedList();
    fake.executions[0]?.next({ values: ['a', 'removed'], nextCursor: 'b' });
    const more = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['c'], nextCursor: null });
    await more;

    // The write's read sends the first page, then the list resets.
    const revalidation = revalidate();
    await fake.executed(3);
    query.resetToInitialPage();
    fake.executions[2]?.next({ values: ['a'], nextCursor: null });
    // The write's read ends on that answer, or sends the first page again.
    await Promise.race([revalidation.done, fake.executed(4)]);
    const seen = {
      sends: fake.executions.length,
      read: revalidation.state.read,
    };
    for (const execution of fake.executions.slice(3)) {
      execution.next({ values: ['a'], nextCursor: null });
    }
    await revalidation.done;

    expect(seen).toEqual({ sends: 3, read: true });
    expect(query.data).toEqual(['a']);
  });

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
