import { networkRevalidated } from '@graphql-cache/exchange/network-revalidation-exchange';
import {
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { createUrqlInfiniteQuery } from './create-urql-infinite-query';
import {
  ARCHIVE,
  DOCUMENT,
  disposals,
  disposeAll,
  LIST,
  makeFakeClient,
  type Page,
  serve,
  type Variables,
} from './create-urql-infinite-query.test-helpers';
import { createPagedNetworkRevalidation } from './paged-network-revalidation';
import { TRACE_PARENT_CONTEXT_KEY } from './trace-parent-exchange';

afterEach(() => {
  disposeAll();
  vi.restoreAllMocks();
});

describe('createUrqlInfiniteQuery under the revalidation exchange', () => {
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
});
