import { CombinedError, type Operation } from '@urql/core';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createUrqlInfiniteQuery } from './create-urql-infinite-query';
import {
  DOCUMENT,
  disposals,
  disposeAll,
  makeFakeClient,
  type Page,
  type Variables,
} from './create-urql-infinite-query.test-helpers';
import { lastSendOrder, sendOrderOf } from './send-order';

afterEach(() => {
  disposeAll();
  vi.restoreAllMocks();
});

describe('createUrqlInfiniteQuery refetches', () => {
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
});
