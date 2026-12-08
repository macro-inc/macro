import { Telemetry, type TraceContext } from '@macro-inc/observability';
import {
  type Client,
  CombinedError,
  type GraphQLRequest,
  type Operation,
  type OperationContext,
  type OperationResult,
} from '@urql/core';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { fromValue } from 'wonka';
import { createUrqlInfiniteQuery } from './create-urql-infinite-query';
import {
  DOCUMENT,
  disposals,
  disposeAll,
  makeFakeClient,
  type Page,
  type Variables,
} from './create-urql-infinite-query.test-helpers';
import { InfiniteQueryObserver } from './infinite-query-observer';
import { lastSendOrder } from './send-order';
import { TRACE_PARENT_CONTEXT_KEY } from './trace-parent-exchange';

/**
 * Two loaded pages, `b, member` then `c` (ending at `lastCursor`), from a
 * query that repairs its cursor chain while `repairs` holds.
 */
async function twoPagesRepairedWhile(
  repairs: () => boolean,
  lastCursor: string | null = null
) {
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
        repairContinuations: repairs(),
      })
    );
    return rootDispose;
  });
  disposals.push(dispose);

  fake.executions[0]?.next({
    values: ['b', 'member'],
    nextCursor: 'after-member',
  });
  const nextPage = query.fetchNextPage();
  fake.executions[1]?.next({ values: ['c'], nextCursor: lastCursor });
  await nextPage;
  expect(query.data).toEqual(['b', 'member', 'c']);
  return { fake, query };
}

/**
 * A new row tops the first page and pushes `member` onto the next one, past
 * where that page's saved cursor starts.
 */
function pushMemberAcross(fake: ReturnType<typeof makeFakeClient>) {
  fake.executions[0]?.next({ values: ['new', 'b'], nextCursor: 'after-b' });
}
afterEach(() => {
  disposeAll();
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

  it('leaves a page that still starts where it did unread in a first-page refetch', async () => {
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

    const refetch = query.refetch({
      requestPolicy: 'network-only',
      scope: 'first-page',
    });
    expect(fake.executions).toHaveLength(3);
    expect(fake.executions[2]?.variables).toEqual({ cursor: null });
    // Nothing arrived: the first page ends where it did.
    fake.executions[2]?.next({
      values: ['first-updated'],
      nextCursor: 'cursor-1',
    });
    await refetch;

    expect(query.data).toEqual(['first-updated', 'second']);
    expect(fake.executions).toHaveLength(3);
    expect(fake.executions[1]?.unsubscribed).toBe(false);
  });

  it('keeps a failed Load More past the pages a first-page refetch left alone', async () => {
    const { fake, query } = await twoPageQuery();

    const nextPage = query.fetchNextPage();
    fake.executions[2]?.fail(
      new CombinedError({ networkError: new Error('offline') })
    );
    await nextPage;
    expect(query.isFetchNextPageError).toBe(true);

    const refetch = query.refetch({ scope: 'first-page' });
    fake.executions[3]?.next({ values: ['a'], nextCursor: 'after-a' });
    await refetch;

    expect(fake.executions).toHaveLength(4);
    expect(query.isFetchNextPageError).toBe(true);
  });

  it('reads the later pages again when a first-page refetch moves where they start', async () => {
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

    fake.executions[0]?.next({ values: ['a', 'b'], nextCursor: 'after-b' });
    const nextPage = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['c', 'd'], nextCursor: null });
    await nextPage;

    // A new row pushes `b` off the first page: the second page must now
    // start after `a`, or `b` would vanish from the list.
    const refetch = query.refetch({ scope: 'first-page' });
    fake.executions[2]?.next({ values: ['new', 'a'], nextCursor: 'after-a' });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-a' });
    fake.executions[3]?.next({ values: ['b', 'c'], nextCursor: 'after-c' });
    await refetch;

    expect(query.data).toEqual(['new', 'a', 'b', 'c']);
    expect(fake.executions[1]?.unsubscribed).toBe(true);
  });

  it('runs a whole-chain refetch asked for during a first-page one after it', async () => {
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

    fake.executions[0]?.next({ values: ['a'], nextCursor: 'after-a' });
    const nextPage = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['b'], nextCursor: null });
    await nextPage;

    const firstPage = query.refetch({ scope: 'first-page' });
    const chain = query.refetch();
    expect(fake.executions).toHaveLength(3);

    fake.executions[2]?.next({ values: ['a'], nextCursor: 'after-a' });
    await firstPage;
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    fake.executions[3]?.next({ values: ['a2'], nextCursor: 'after-a' });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    expect(fake.executions[4]?.variables).toEqual({ cursor: 'after-a' });
    fake.executions[4]?.next({ values: ['b2'], nextCursor: null });
    await chain;

    expect(query.data).toEqual(['a2', 'b2']);
  });

  /** A two-page query over the fake client, both pages loaded. */
  async function twoPageQuery() {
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
    fake.executions[0]?.next({ values: ['a'], nextCursor: 'after-a' });
    const nextPage = query.fetchNextPage();
    fake.executions[1]?.next({ values: ['b'], nextCursor: 'after-b' });
    await nextPage;
    return { fake, query };
  }

  it('loads the next page asked for during a first-page refetch even when that refetch fails', async () => {
    const { fake, query } = await twoPageQuery();

    const firstPage = query.refetch({
      throwOnError: true,
      scope: 'first-page',
    });
    const nextPage = query.fetchNextPage();
    fake.executions[2]?.fail(
      new CombinedError({ networkError: new Error('offline') })
    );
    await expect(firstPage).rejects.toThrow();

    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-b' });
    fake.executions[3]?.next({ values: ['c'], nextCursor: null });
    await nextPage;
    expect(query.data).toEqual(['a', 'b', 'c']);
  });

  it('reads the first page after a refetch in flight when the read must follow it', async () => {
    const { fake, query } = await twoPageQuery();

    const chain = query.refetch();
    fake.executions[2]?.next({ values: ['a'], nextCursor: 'after-a' });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    // A first-page read that must follow the chain waits for it, then reads.
    const firstPage = query.refetch({ scope: 'first-page', fresh: true });
    fake.executions[3]?.next({ values: ['b'], nextCursor: 'after-b' });
    await chain;

    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    expect(fake.executions[4]?.variables).toEqual({ cursor: null });
    fake.executions[4]?.next({ values: ['new', 'a'], nextCursor: 'after-a' });
    await firstPage;
    expect(query.data).toEqual(['new', 'a', 'b']);
  });

  it('takes over a first-page refetch whose caller stopped waiting for a read that never answers', async () => {
    const { fake, query } = await twoPageQuery();
    const deadline = new AbortController();
    const stalled = query.refetch({
      scope: 'first-page',
      fresh: true,
      signal: deadline.signal,
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    deadline.abort();

    const retry = query.refetch({ scope: 'first-page', fresh: true });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: null });
    fake.executions[3]?.next({ values: ['new', 'a'], nextCursor: 'after-a' });
    await Promise.all([stalled, retry]);

    expect(query.data).toEqual(['new', 'a', 'b']);
    expect(fake.executions).toHaveLength(4);
  });

  it('mends a later page an earlier refetch left behind when a first-page refetch finds it', async () => {
    const { fake, query } = await twoPageQuery();
    const third = query.fetchNextPage();
    fake.executions[2]?.next({ values: ['c'], nextCursor: null });
    await third;

    // A refetch moves the second page's end, then fails to read the third.
    const chain = query.refetch();
    fake.executions[3]?.next({ values: ['a'], nextCursor: 'after-a' });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    fake.executions[4]?.next({ values: ['b', 'b2'], nextCursor: 'after-b2' });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(6));
    fake.executions[5]?.fail(
      new CombinedError({ networkError: new Error('offline') })
    );
    await chain;

    const firstPage = query.refetch({ scope: 'first-page' });
    fake.executions[6]?.next({ values: ['a'], nextCursor: 'after-a' });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(8));
    expect(fake.executions[7]?.variables).toEqual({ cursor: 'after-b2' });
    fake.executions[7]?.next({ values: ['c'], nextCursor: null });
    await firstPage;
    expect(query.data).toEqual(['a', 'b', 'b2', 'c']);
  });

  it('drops a Load More failure that recovered while a first-page refetch read', async () => {
    const { fake, query } = await twoPageQuery();
    const nextPage = query.fetchNextPage();
    fake.executions[2]?.fail(
      new CombinedError({ networkError: new Error('offline') })
    );
    await nextPage;
    expect(query.isFetchNextPageError).toBe(true);

    const refetch = query.refetch({ scope: 'first-page' });
    fake.executions[2]?.next({ values: ['c'], nextCursor: null });
    fake.executions[3]?.next({ values: ['a'], nextCursor: 'after-a' });
    await refetch;

    expect(query.isFetchNextPageError).toBe(false);
    expect(query.data).toEqual(['a', 'b', 'c']);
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

  it('reads a later page again from where the page before it now ends', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    expect(fake.executions[2]?.variables).toEqual({ cursor: 'after-b' });
    // The stale page stays until its replacement lands.
    expect(query.data).toEqual(['new', 'b', 'c']);
    expect(query.isFetching).toBe(true);

    fake.executions[2]?.next({ values: ['member', 'c'], nextCursor: null });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['new', 'b', 'member', 'c'])
    );
    expect(fake.executions[1]?.unsubscribed).toBe(true);
    expect(query.isFetching).toBe(false);
    expect(fake.executions).toHaveLength(3);
  });

  it('leaves a broken cursor chain alone until repairs are on', async () => {
    const [repairs, setRepairs] = createSignal(false);
    const { fake, query } = await twoPagesRepairedWhile(repairs);

    pushMemberAcross(fake);
    await Promise.resolve();
    expect(fake.executions).toHaveLength(2);
    expect(query.data).toEqual(['new', 'b', 'c']);

    setRepairs(true);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    expect(fake.executions[2]?.variables).toEqual({ cursor: 'after-b' });
    fake.executions[2]?.next({ values: ['member', 'c'], nextCursor: null });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['new', 'b', 'member', 'c'])
    );
  });

  it('drops the pages after one that now ends the list', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    fake.executions[0]?.next({
      values: ['b', 'member', 'c'],
      nextCursor: null,
    });
    await vi.waitFor(() => expect(query.data).toEqual(['b', 'member', 'c']));
    expect(fake.executions[1]?.unsubscribed).toBe(true);
    expect(fake.executions).toHaveLength(2);
    expect(query.hasNextPage).toBe(false);
  });

  it('keeps the stale page when a repair fails and tries again on the next read', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const offline = new CombinedError({ networkError: new Error('offline') });
    fake.executions[2]?.fail(offline);
    await vi.waitFor(() => expect(query.error).toBe(offline));
    expect(query.data).toEqual(['new', 'b', 'c']);
    expect(fake.executions[1]?.unsubscribed).toBe(false);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    fake.executions[3]?.next({ values: ['member', 'c'], nextCursor: null });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['new', 'b', 'member', 'c'])
    );
    expect(query.error).toBeNull();
  });

  it('asks for the next page from the end of a repaired chain', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true, 'after-c');

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const thirdPage = query.fetchNextPage();
    await Promise.resolve();
    // The next page waits for the repair, which may move where it starts.
    expect(fake.executions).toHaveLength(3);

    fake.executions[2]?.next({
      values: ['member', 'c'],
      nextCursor: 'after-c',
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-c' });
    fake.executions[3]?.next({ values: ['d'], nextCursor: null });
    await thirdPage;
    expect(query.data).toEqual(['new', 'b', 'member', 'c', 'd']);
  });

  it('leaves the chain to a refetch that starts while it is broken', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const refetch = query.refetch();
    await Promise.resolve();
    // The refetch reads the first page again and stops the repair; no repair
    // starts against the cursor the first page is about to replace.
    expect(fake.executions[2]?.unsubscribed).toBe(true);
    expect(fake.executions).toHaveLength(4);

    fake.executions[3]?.next({
      values: ['newer', 'new'],
      nextCursor: 'after-new',
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    expect(fake.executions[4]?.variables).toEqual({ cursor: 'after-new' });
    fake.executions[4]?.next({
      values: ['b', 'member', 'c'],
      nextCursor: null,
    });
    await refetch;
    expect(query.data).toEqual(['newer', 'new', 'b', 'member', 'c']);
    await Promise.resolve();
    expect(fake.executions).toHaveLength(5);
  });

  it('stops a repair before a caller’s refetch waits for the next page queued behind it', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true, 'after-c');

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const thirdPage = query.fetchNextPage();
    const caller = new AbortController();
    const refetch = query.refetch({ signal: caller.signal });
    await Promise.resolve();
    // The refetch rebuilds the chain, so the repair's read has nothing left
    // to do, and the next page and the refetch never wait for it.
    expect(fake.executions[2]?.unsubscribed).toBe(true);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-c' });
    fake.executions[3]?.next({ values: ['d'], nextCursor: null });
    await thirdPage;
    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    expect(fake.executions[4]?.variables).toEqual({ cursor: null });

    fake.executions[4]?.next({ values: ['new', 'b'], nextCursor: 'after-b' });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(6));
    expect(fake.executions[5]?.variables).toEqual({ cursor: 'after-b' });
    fake.executions[5]?.next({
      values: ['member', 'c'],
      nextCursor: 'after-c',
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(7));
    fake.executions[6]?.next({ values: ['d'], nextCursor: null });
    await refetch;
    expect(query.data).toEqual(['new', 'b', 'member', 'c', 'd']);
  });

  it('repairs the chain after all when the caller’s refetch it stopped for ends unsent', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true, 'after-c');

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const thirdPage = query.fetchNextPage();
    const caller = new AbortController();
    const refetch = query.refetch({ signal: caller.signal });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    caller.abort();
    fake.executions[3]?.next({ values: ['d'], nextCursor: null });
    await thirdPage;
    await refetch;

    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    expect(fake.executions[4]?.variables).toEqual({ cursor: 'after-b' });
    fake.executions[4]?.next({
      values: ['member', 'c'],
      nextCursor: 'after-c',
    });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['new', 'b', 'member', 'c', 'd'])
    );
    expect(fake.executions).toHaveLength(5);
  });

  it('goes idle and settles a read when the caller’s refetch it stopped for ends unsent and the next page has nothing left', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true, 'after-c');

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const thirdPage = query.fetchNextPage();
    let answer: 'read' | 'unread' | undefined;
    const read = (async () => {
      answer = await query.readSince(0);
    })();
    // A live update heals the chain, and the last page now ends the list.
    fake.executions[0]?.next({
      values: ['b', 'member'],
      nextCursor: 'after-member',
    });
    fake.executions[1]?.next({ values: ['c'], nextCursor: null });
    const caller = new AbortController();
    const refetch = query.refetch({ signal: caller.signal });
    caller.abort();
    await thirdPage;
    await refetch;

    await vi.waitFor(() => expect(answer).toBe('read'));
    await read;
    expect(query.isFetching).toBe(false);
    expect(fake.executions).toHaveLength(3);
  });

  it('repairs a page that moves after a pass last looked and before it ends', async () => {
    const observer = InfiniteQueryObserver.prototype as unknown as {
      checkContinuations(): { kind: string };
    };
    const check = observer.checkContinuations;
    let moveAfterLook: (() => void) | undefined;
    // Only a pass looks at the chain while it repairs; the move lands after
    // the pass's last look, before the pass ends.
    vi.spyOn(observer, 'checkContinuations').mockImplementation(function (
      this: unknown
    ) {
      const chain = check.call(this);
      if (chain.kind === 'holds' && moveAfterLook) {
        queueMicrotask(moveAfterLook);
        moveAfterLook = undefined;
      }
      return chain;
    });
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    moveAfterLook = () =>
      fake.executions[0]?.next({
        values: ['newer', 'new'],
        nextCursor: 'after-new',
      });
    fake.executions[2]?.next({ values: ['member', 'c'], nextCursor: null });

    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-new' });
    fake.executions[3]?.next({
      values: ['b', 'member', 'c'],
      nextCursor: null,
    });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['newer', 'new', 'b', 'member', 'c'])
    );
  });

  it('repairs again once a pagination reset ends the wait of a fresh refetch behind one whose read never answers', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    // The first refetch's read of the first page is never answered.
    const first = query.refetch();
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    expect(fake.executions[2]?.variables).toEqual({ cursor: null });
    const fresh = query.refetch({ fresh: true });
    query.resetToInitialPage();

    const secondPage = query.fetchNextPage();
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-member' });
    fake.executions[3]?.next({ values: ['c'], nextCursor: null });
    await secondPage;
    // The cache moves the first page while its network read is still out.
    fake.executions[2]?.reply(
      { values: ['new', 'b'], nextCursor: 'after-b' },
      { stale: true }
    );

    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    expect(fake.executions[4]?.variables).toEqual({ cursor: 'after-b' });
    await fresh;
    expect(first).toBeInstanceOf(Promise);
  });

  /**
   * A refetch of both pages, during which a new row pushes `member` from
   * the first page onto the second after the refetch asked for the second
   * from the old cursor; the chain it leaves is broken, so a repair reads
   * the second page again (execution 4). A write committed as the refetch
   * started asks whether the list has read it.
   */
  async function refetchThatLeavesARepair() {
    const { fake, query } = await twoPagesRepairedWhile(() => true);
    const cutoff = lastSendOrder();
    const refetch = query.refetch();
    let answer: 'read' | 'unread' | undefined;
    const read = (async () => {
      answer = await query.readSince(cutoff);
    })();
    fake.executions[2]?.next({
      values: ['b', 'member'],
      nextCursor: 'after-member',
    });
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    fake.executions[2]?.next({ values: ['new', 'b'], nextCursor: 'after-b' });
    fake.executions[3]?.next({ values: ['c'], nextCursor: null });
    await refetch;
    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    expect(fake.executions[4]?.variables).toEqual({ cursor: 'after-b' });
    return { fake, query, read, answer: () => answer };
  }

  it('counts a write read only once the repair a refetch leaves has read its page', async () => {
    const { fake, query, read, answer } = await refetchThatLeavesARepair();
    await Promise.resolve();
    // Every page shows an answer sent after the write, but `member` is on
    // neither until the repair lands.
    expect(answer()).toBeUndefined();

    fake.executions[4]?.next({ values: ['member', 'c'], nextCursor: null });
    await read;
    expect(answer()).toBe('read');
    expect(query.data).toEqual(['new', 'b', 'member', 'c']);
  });

  it('counts a write unread when the repair a refetch leaves fails', async () => {
    const { fake, read, answer } = await refetchThatLeavesARepair();
    fake.executions[4]?.fail(
      new CombinedError({ networkError: new Error('offline') })
    );
    await read;
    expect(answer()).toBe('unread');
  });

  it('lets a queued next page go ahead when the page before a repair moves again', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true, 'after-c');

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const thirdPage = query.fetchNextPage();
    // Another new row pushes `b` across while the repair reads.
    fake.executions[0]?.next({
      values: ['newer', 'new'],
      nextCursor: 'after-new',
    });
    fake.executions[2]?.next({
      values: ['member', 'c'],
      nextCursor: 'after-c',
    });

    // The outdated read is dropped and the pass ends, so the next page goes.
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-c' });
    expect(fake.executions[1]?.unsubscribed).toBe(false);
    fake.executions[3]?.next({ values: ['d'], nextCursor: null });
    await thirdPage;

    // Then the next pass repairs from where the first page now ends.
    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    expect(fake.executions[4]?.variables).toEqual({ cursor: 'after-new' });
    fake.executions[4]?.next({
      values: ['b', 'member', 'c'],
      nextCursor: 'after-c',
    });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['newer', 'new', 'b', 'member', 'c', 'd'])
    );
    expect(query.isFetching).toBe(false);
    expect(fake.executions).toHaveLength(5);
  });

  it('records a repair pass on a span its reads send in', async () => {
    const recorded: Record<string, unknown> = {};
    const repairSpan = {
      setAttr: (name: string, value: unknown) => {
        recorded[name] = value;
      },
      error: vi.fn(),
      end: vi.fn(),
      run: vi.fn(<T,>(work: () => T) => work()),
    };
    const span = Telemetry.span.bind(Telemetry) as (
      ...args: unknown[]
    ) => unknown;
    vi.spyOn(Telemetry, 'span').mockImplementation(((
      name: string,
      ...rest: unknown[]
    ) =>
      name === 'urql.continuation_repair'
        ? repairSpan
        : span(name, ...rest)) as typeof Telemetry.span);
    const { fake } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    // The read's request runs in the pass; the kept page re-sent later (cache
    // recovery) joins no trace, since the pass has ended by then.
    const trace: TraceContext | undefined =
      fake.executions[2]?.context[TRACE_PARENT_CONTEXT_KEY];
    trace?.run(() => 'sent');
    trace?.run(() => 're-sent');
    expect(repairSpan.run).toHaveBeenCalledOnce();
    fake.executions[2]?.next({ values: ['member', 'c'], nextCursor: null });
    await vi.waitFor(() => expect(repairSpan.end).toHaveBeenCalledOnce());
    expect(recorded).toEqual({
      'urql.repair.operation': 'Page',
      'urql.repair.pages': 2,
      'urql.repair.paused_ms': 0,
      'urql.repair.pages_read': 1,
      'urql.repair.pages_dropped': 0,
      'urql.repair.outcome': 'done',
    });
    expect(repairSpan.error).not.toHaveBeenCalled();
  });

  it('clears a failed repair once the chain holds again', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const offline = new CombinedError({ networkError: new Error('offline') });
    fake.executions[2]?.fail(offline);
    await vi.waitFor(() => expect(query.error).toBe(offline));

    // The new row goes, and the first page ends where it did.
    fake.executions[0]?.next({
      values: ['b', 'member'],
      nextCursor: 'after-member',
    });
    await vi.waitFor(() => expect(query.error).toBeNull());
    expect(query.data).toEqual(['b', 'member', 'c']);
    expect(fake.executions).toHaveLength(3);
  });

  /**
   * Two loaded pages whose repair read fails, with the move landing after the
   * pass took the failure and returned, and before the pass ends. `errors` holds every
   * error the query showed from then on.
   */
  async function repairFailingAsAPageMoves(
    move: (fake: ReturnType<typeof makeFakeClient>) => void,
    {
      repairs = () => true,
      beforeFailure,
    }: { repairs?: () => boolean; beforeFailure?: () => void } = {}
  ) {
    const observer = InfiniteQueryObserver.prototype as unknown as {
      replacePage(...args: unknown[]): Promise<{ kind: string }>;
    };
    const replace = observer.replacePage;
    let afterFailure: (() => void) | undefined;
    vi.spyOn(observer, 'replacePage').mockImplementation(async function (
      this: unknown,
      ...args: unknown[]
    ) {
      const outcome = await replace.apply(this, args);
      if (outcome.kind === 'failed' && afterFailure) {
        // One microtask on, the pass has taken the failure and returned;
        // the pass ends one after that.
        const move = afterFailure;
        queueMicrotask(() => queueMicrotask(move));
        afterFailure = undefined;
      }
      return outcome;
    });
    const { fake, query } = await twoPagesRepairedWhile(repairs);
    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    afterFailure = () => move(fake);
    const errors: unknown[] = [];
    createRoot((dispose) => {
      disposals.push(dispose);
      createComputed(() => errors.push(query.error));
    });
    beforeFailure?.();
    const offline = new CombinedError({ networkError: new Error('offline') });
    fake.executions[2]?.fail(offline);
    return { fake, query, offline, errors };
  }

  it('repairs from where a page moved after a repair read failed and before the pass ended', async () => {
    const { fake, query, offline, errors } = await repairFailingAsAPageMoves(
      (fake) =>
        fake.executions[0]?.next({
          values: ['newer', 'new'],
          nextCursor: 'after-new',
        })
    );

    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-new' });
    // The failure was for a cursor the chain has left: never shown, even to
    // the update that moved the page.
    expect(query.error).toBeNull();
    expect(errors).not.toContain(offline);
  });

  it('arms no pause for a failed read a page outdated after repairs were turned off', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      const [repairs, setRepairs] = createSignal(true);
      const { fake, query, offline, errors } = await repairFailingAsAPageMoves(
        (fake) =>
          fake.executions[0]?.next({
            values: ['newer', 'new'],
            nextCursor: 'after-new',
          }),
        { repairs, beforeFailure: () => setRepairs(false) }
      );
      let answer: 'read' | 'unread' | undefined;
      const read = (async () => {
        answer = await query.readSince(0);
      })();

      // No repair would run, so a read of the list waits for no timer.
      await vi.advanceTimersByTimeAsync(0);
      expect(answer).toBe('read');
      await read;
      expect(query.isFetching).toBe(false);
      expect(fake.executions).toHaveLength(3);
      expect(errors).not.toContain(offline);
    } finally {
      vi.useRealTimers();
    }
  });

  it('lets a read of the list answer once repairs are turned off during a repair pause', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      const [repairs, setRepairs] = createSignal(true);
      const { fake, query } = await twoPagesRepairedWhile(repairs);
      pushMemberAcross(fake);
      await vi.advanceTimersByTimeAsync(0);
      expect(fake.executions).toHaveLength(3);
      // The first page moves while the repair read is out, so the pass is
      // cut short and pauses before the next one.
      fake.executions[0]?.next({
        values: ['newer', 'new'],
        nextCursor: 'after-new',
      });
      fake.executions[2]?.next({ values: ['member', 'c'], nextCursor: null });
      await vi.advanceTimersByTimeAsync(0);
      expect(query.isFetching).toBe(false);
      let answer: 'read' | 'unread' | undefined;
      const read = (async () => {
        answer = await query.readSince(0);
      })();
      await vi.advanceTimersByTimeAsync(25);
      expect(answer).toBeUndefined();

      setRepairs(false);
      await vi.advanceTimersByTimeAsync(0);
      expect(answer).toBe('read');
      await read;
      await vi.advanceTimersByTimeAsync(1_000);
      expect(fake.executions).toHaveLength(3);
    } finally {
      vi.useRealTimers();
    }
  });

  it('pauses, doubling, between failed repair reads when a page moves after each one', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      const observer = InfiniteQueryObserver.prototype as unknown as {
        replacePage(...args: unknown[]): Promise<{ kind: string }>;
      };
      const replace = observer.replacePage;
      const moves: (() => void)[] = [];
      vi.spyOn(observer, 'replacePage').mockImplementation(async function (
        this: unknown,
        ...args: unknown[]
      ) {
        const outcome = await replace.apply(this, args);
        const move = outcome.kind === 'failed' ? moves.shift() : undefined;
        if (move) queueMicrotask(move);
        return outcome;
      });
      const { fake, query } = await twoPagesRepairedWhile(() => true);
      pushMemberAcross(fake);
      await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
      // The first page flips between two tops, once after each failed read.
      moves.push(
        () =>
          fake.executions[0]?.next({
            values: ['newer', 'new'],
            nextCursor: 'after-new',
          }),
        () =>
          fake.executions[0]?.next({
            values: ['new', 'b'],
            nextCursor: 'after-b',
          })
      );
      const offline = new CombinedError({ networkError: new Error('offline') });

      // The shortest pause is 250 ms, and each pass cut short doubles it.
      fake.executions[2]?.fail(offline);
      await vi.advanceTimersByTimeAsync(249);
      expect(fake.executions).toHaveLength(3);
      expect(query.error).toBeNull();
      await vi.advanceTimersByTimeAsync(1);
      expect(fake.executions).toHaveLength(4);
      expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-new' });

      fake.executions[3]?.fail(offline);
      await vi.advanceTimersByTimeAsync(499);
      expect(fake.executions).toHaveLength(4);
      await vi.advanceTimersByTimeAsync(1);
      expect(fake.executions).toHaveLength(5);
      expect(fake.executions[4]?.variables).toEqual({ cursor: 'after-b' });

      // A failure the chain stays broken at waits for the next page update.
      fake.executions[4]?.fail(offline);
      await vi.advanceTimersByTimeAsync(10_000);
      expect(fake.executions).toHaveLength(5);
      expect(query.error).toBe(offline);
    } finally {
      vi.useRealTimers();
    }
  });

  it('clears a failed repair whose chain a page healed after the read failed and before the pass ended', async () => {
    const { fake, query, offline, errors } = await repairFailingAsAPageMoves(
      (fake) =>
        fake.executions[0]?.next({
          values: ['b', 'member'],
          nextCursor: 'after-member',
        })
    );

    await vi.waitFor(() => expect(query.isFetching).toBe(false));
    expect(query.error).toBeNull();
    expect(query.data).toEqual(['b', 'member', 'c']);
    expect(fake.executions).toHaveLength(3);
    expect(errors).not.toContain(offline);
  });

  it('keeps the stale page when a repair read comes back with an error', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const partial = new CombinedError({
      graphQLErrors: ['partial failure'],
    });
    fake.executions[2]?.partial({ values: [], nextCursor: null }, partial);
    await vi.waitFor(() => expect(query.error).toBe(partial));
    expect(query.data).toEqual(['new', 'b', 'c']);
    expect(fake.executions[1]?.unsubscribed).toBe(false);
  });

  it('waits before reading again while the page before a repair keeps moving', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    fake.executions[0]?.next({
      values: ['newer', 'new'],
      nextCursor: 'after-new',
    });
    fake.executions[2]?.next({ values: ['member', 'c'], nextCursor: null });
    // The outdated read is dropped, and the query rests before the next pass,
    // however often the first page moves meanwhile.
    await vi.waitFor(() => expect(query.isFetching).toBe(false));
    for (const top of ['a', 'z', 'newest']) {
      fake.executions[0]?.next({
        values: [top, 'newer'],
        nextCursor: 'after-newer',
      });
      await Promise.resolve();
    }
    expect(fake.executions).toHaveLength(3);
    expect(query.isFetching).toBe(false);

    // One pass then reads from where the first page ends by then.
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-newer' });
    fake.executions[3]?.next({
      values: ['new', 'b', 'member', 'c'],
      nextCursor: null,
    });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['newest', 'newer', 'new', 'b', 'member', 'c'])
    );
    expect(query.isFetching).toBe(false);
  });

  it('lets a failed read for a cursor the chain has left go to the current one', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    fake.executions[0]?.next({
      values: ['newer', 'new'],
      nextCursor: 'after-new',
    });
    fake.executions[2]?.fail(
      new CombinedError({ networkError: new Error('offline') })
    );

    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-new' });
    expect(query.error).toBeNull();
    fake.executions[3]?.next({
      values: ['b', 'member', 'c'],
      nextCursor: null,
    });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['newer', 'new', 'b', 'member', 'c'])
    );
  });

  it('keeps the later pages when the page before them comes back with an error', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    // A partial response can leave out the cursor the page ends at.
    fake.executions[0]?.partial(
      { values: ['new', 'b'], nextCursor: null },
      new CombinedError({ graphQLErrors: ['partial failure'] })
    );
    await vi.waitFor(() => expect(query.data).toEqual(['new', 'b', 'c']));
    await Promise.resolve();
    expect(fake.executions[1]?.unsubscribed).toBe(false);
    expect(fake.executions).toHaveLength(2);
  });

  it('clears a next page error once a repair replaces that page', async () => {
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
          repairContinuations: true,
        })
      );
      return rootDispose;
    });
    disposals.push(dispose);
    fake.executions[0]?.next({
      values: ['b', 'member'],
      nextCursor: 'after-member',
    });
    const nextPage = query.fetchNextPage();
    fake.executions[1]?.partial(
      { values: ['c'], nextCursor: null },
      new CombinedError({ graphQLErrors: ['partial failure'] })
    );
    await nextPage;
    expect(query.isFetchNextPageError).toBe(true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    fake.executions[2]?.next({ values: ['member', 'c'], nextCursor: null });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['new', 'b', 'member', 'c'])
    );
    expect(query.isFetchNextPageError).toBe(false);
    expect(query.error).toBeNull();
  });

  it('starts no repair from the notification that a pass has ended', async () => {
    const fake = makeFakeClient();
    const options = {
      query: DOCUMENT,
      initialPageParam: null,
      variables: (cursor: string | null) => ({ cursor }),
      getNextPageParam: (lastPage: Page) => lastPage.nextCursor,
      select: ({ pages }: { pages: Page[] }) =>
        pages.flatMap((page) => page.values),
      repairContinuations: true,
    };
    const observer = new InfiniteQueryObserver<
      Page,
      Variables,
      string | null,
      string[]
    >(fake.client, options);
    // A listener that applies its options again on every notification, as
    // a reactive host can; once per notification, not from its own.
    let applying = false;
    const unsubscribe = observer.subscribe(() => {
      if (applying) return;
      applying = true;
      try {
        observer.setOptions(options, fake.client);
      } finally {
        applying = false;
      }
    });
    disposals.push(() => {
      unsubscribe();
      observer.destroy();
    });
    fake.executions[0]?.next({
      values: ['b', 'member'],
      nextCursor: 'after-member',
    });
    const nextPage = observer.fetchNextPage();
    fake.executions[1]?.next({ values: ['c'], nextCursor: null });
    await nextPage;

    // A failed read waits for the next page update.
    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const offline = new CombinedError({ networkError: new Error('offline') });
    fake.executions[2]?.fail(offline);
    await vi.waitFor(() =>
      expect(observer.getCurrentResult().error).toBe(offline)
    );
    expect(fake.executions).toHaveLength(3);

    // A pass a moving page cuts short rests first.
    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    fake.executions[0]?.next({
      values: ['newer', 'new'],
      nextCursor: 'after-new',
    });
    fake.executions[3]?.next({ values: ['member', 'c'], nextCursor: null });
    await vi.waitFor(() =>
      expect(observer.getCurrentResult().isFetching).toBe(false)
    );
    expect(fake.executions).toHaveLength(4);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(5));
    expect(fake.executions[4]?.variables).toEqual({ cursor: 'after-new' });
  });

  it('tries a failed repair again when repairs turn back on', async () => {
    const [repairs, setRepairs] = createSignal(true);
    const { fake, query } = await twoPagesRepairedWhile(repairs);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    const offline = new CombinedError({ networkError: new Error('offline') });
    fake.executions[2]?.fail(offline);
    await vi.waitFor(() => expect(query.error).toBe(offline));

    // The section leaves the screen and comes back.
    setRepairs(false);
    await Promise.resolve();
    expect(fake.executions).toHaveLength(3);
    setRepairs(true);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(4));
    expect(fake.executions[3]?.variables).toEqual({ cursor: 'after-b' });
    fake.executions[3]?.next({ values: ['member', 'c'], nextCursor: null });
    await vi.waitFor(() =>
      expect(query.data).toEqual(['new', 'b', 'member', 'c'])
    );
    expect(query.error).toBeNull();
  });

  it('stops a repair when the list goes back to its first page', async () => {
    const { fake, query } = await twoPagesRepairedWhile(() => true);

    pushMemberAcross(fake);
    await vi.waitFor(() => expect(fake.executions).toHaveLength(3));
    query.resetToInitialPage();
    expect(fake.executions[2]?.unsubscribed).toBe(true);
    expect(query.data).toEqual(['new', 'b']);
    expect(query.isFetching).toBe(false);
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

  it('reads no selector while it has no pages', () => {
    const fake = makeFakeClient();
    const readSelect = vi.fn(() => {
      throw new Error('the selector is not ready');
    });
    const dispose = createRoot((rootDispose) => {
      createUrqlInfiniteQuery<Page, Variables, string | null, string[]>(() => ({
        query: DOCUMENT,
        client: fake.client,
        enabled: false,
        initialPageParam: null,
        getNextPageParam: (lastPage: Page) => lastPage.nextCursor,
        get select() {
          return readSelect();
        },
      }));
      return rootDispose;
    });
    disposals.push(dispose);

    expect(readSelect).not.toHaveBeenCalled();
    expect(fake.executions).toHaveLength(0);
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

  it('preserves background errorOrigin across stale empty re-execution frames', async () => {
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
    const bg = query.fetchNextPage({ background: true });
    const bgError1 = new CombinedError({
      graphQLErrors: [new Error('bg failure 1')],
    });
    fake.executions[1]?.fail(bgError1);
    await bg;
    expect(query.pageErrors).toEqual([
      { error: bgError1, source: 'background-continuation' },
    ]);

    // A stale replay frame (no data, no error, stale: true) must not clear background origin.
    fake.executions[1]?.reply(null, { stale: true, hasNext: false });
    const bgError2 = new CombinedError({
      graphQLErrors: [new Error('bg failure 2')],
    });
    fake.executions[1]?.fail(bgError2);
    expect(query.pageErrors).toEqual([
      { error: bgError2, source: 'background-continuation' },
    ]);
  });

  it('prunes unreachable empty continuation pages when fetching a shifted cursor', async () => {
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
    const failed = query.fetchNextPage();
    const err1 = new CombinedError({
      networkError: new Error('explicit cursor-1 failed'),
    });
    fake.executions[1]?.fail(err1);
    await failed;
    expect(query.pageErrors).toEqual([{ error: err1, source: 'continuation' }]);

    // Page 0 shifts to cursor-2; fetching cursor-2 prunes orphaned cursor-1.
    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-2' });
    const shifted = query.fetchNextPage();
    expect(fake.executions[1]?.unsubscribed).toBe(true);
    fake.executions[2]?.next({ values: ['second'], nextCursor: 'cursor-3' });
    await shifted;

    expect(query.data).toEqual(['first', 'second']);
    expect(query.isFetchNextPageError).toBe(false);
    expect(query.error).toBeNull();
    expect(query.pageErrors).toEqual([]);
  });

  it('allows a synchronous retry from a reactive subscriber when fetchNextPage settles', async () => {
    const fake = makeFakeClient();
    let query!: ReturnType<
      typeof createUrqlInfiniteQuery<Page, Variables, string | null, string[]>
    >;
    let retryPromise: Promise<unknown> | undefined;
    let triggered = false;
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
      createComputed(() => {
        if (
          !triggered &&
          query.isFetchNextPageError &&
          !query.isFetchingNextPage
        ) {
          triggered = true;
          retryPromise = query.fetchNextPage();
        }
      });
      return rootDispose;
    });
    disposals.push(dispose);

    fake.executions[0]?.next({ values: ['first'], nextCursor: 'cursor-1' });
    const bg = query.fetchNextPage({ background: true });
    const bgError = new CombinedError({
      graphQLErrors: [new Error('settled bg failure')],
    });
    fake.executions[1]?.fail(bgError);
    await bg;

    expect(fake.executions).toHaveLength(3);
    expect(query.isFetchingNextPage).toBe(true);
    expect(query.pageErrors).toEqual([
      { error: bgError, source: 'background-continuation' },
    ]);

    fake.executions[2]?.next({ values: ['second'], nextCursor: null });
    await retryPromise;
    expect(query.data).toEqual(['first', 'second']);
    expect(query.pageErrors).toEqual([]);
  });
});
