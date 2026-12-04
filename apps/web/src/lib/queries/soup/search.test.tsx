import type { EntityData, WithSearch } from '@entity';
import { queryClient } from '@queries/client';
import { cleanup, render, waitFor } from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import { okAsync, ResultAsync } from 'neverthrow';
import { createRenderEffect, createSignal, Suspense } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { type SearchSoupQueryArgs, useSearchSoupQuery } from './search';

const server = vi.hoisted(() => ({ search: vi.fn() }));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { staleTime: 5 * 60_000, retry: false } },
    }),
  };
});
vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/featureFlags')>()),
  ENABLE_SEARCH_SERVICE: true,
}));
vi.mock('@core/context/channels', () => ({
  useChannelDirectory: () => ({ channels: () => [] }),
}));
vi.mock('@service-search/client', () => ({
  searchClient: { search: server.search },
}));
vi.mock('@queries/soup/transform-utils', () => ({
  createSearchResponseItemMapper:
    () =>
    ({ id, type, search }: { id: string; type?: string; search?: object }) => [
      { type: type ?? 'calendar_event', id, search: search ?? {} },
    ],
  mapChannelSearchResultItem: vi.fn(),
  channelSearchMetadata: () => [],
}));

afterEach(() => {
  cleanup();
  queryClient.clear();
  server.search.mockReset();
});

const args = (): SearchSoupQueryArgs => ({
  params: { cursor: null, page_size: 10 },
  body: { match_type: 'partial', search_on: 'name', query: 'quokka' },
});

function answer(...ids: string[]) {
  return okAsync({ results: ids.map((id) => ({ id })), next_cursor: null });
}

function searchTwice(staleTime?: number) {
  const [shown, setShown] = createSignal(true);
  const seen: string[][] = [];
  function Menu() {
    const query = useSearchSoupQuery(args, () => ({ staleTime }));
    createRenderEffect(() =>
      seen.push(query.isSuccess ? query.data.map(({ id }) => id) : [])
    );
    return null;
  }
  render(() => (
    <QueryClientProvider client={queryClient}>
      {shown() ? <Menu /> : null}
    </QueryClientProvider>
  ));
  return { seen, hide: () => setShown(false), show: () => setShown(true) };
}

it('asks again when a search with no stale time is shown again, keeping the earlier answer until it lands', async () => {
  server.search
    .mockReturnValueOnce(answer('shared-event'))
    .mockReturnValueOnce(answer());
  const menu = searchTwice(0);
  await waitFor(() => expect(menu.seen.at(-1)).toEqual(['shared-event']));

  menu.hide();
  menu.show();
  expect(menu.seen.at(-1)).toEqual(['shared-event']);
  await waitFor(() => expect(menu.seen.at(-1)).toEqual([]));
  expect(server.search).toHaveBeenCalledTimes(2);
});

it('replays a fresh answer when shown again under the default stale time', async () => {
  server.search.mockReturnValue(answer('shared-event'));
  const menu = searchTwice();
  await waitFor(() => expect(menu.seen.at(-1)).toEqual(['shared-event']));

  menu.hide();
  menu.show();
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(menu.seen.at(-1)).toEqual(['shared-event']);
  expect(server.search).toHaveBeenCalledTimes(1);
});

function searchFor(query: string) {
  const seen: boolean[] = [];
  function Menu() {
    const search = useSearchSoupQuery(() => ({
      ...args(),
      body: { ...args().body, query },
    }));
    createRenderEffect(() => seen.push(search.isEnabled));
    return null;
  }
  render(() => (
    <QueryClientProvider client={queryClient}>
      <Menu />
    </QueryClientProvider>
  ));
  return seen;
}

it('sends a one- or two-character query to the search service', async () => {
  server.search.mockReturnValue(answer('pull-request'));

  expect(searchFor('pr').at(-1)).toBe(true);
  await waitFor(() =>
    expect(server.search).toHaveBeenCalledWith(
      expect.objectContaining({
        request: expect.objectContaining({ query: 'pr' }),
      }),
      expect.anything()
    )
  );
  expect(searchFor('a').at(-1)).toBe(true);
});

it('does not send a blank query to the search service', () => {
  expect(searchFor('   ').at(-1)).toBe(false);
  expect(server.search).not.toHaveBeenCalled();
});

it('does not send quote marks around nothing to the search service', () => {
  expect(searchFor('"').at(-1)).toBe(false);
  expect(searchFor('" "').at(-1)).toBe(false);
  expect(searchFor('“').at(-1)).toBe(false);
  expect(searchFor('“ ”').at(-1)).toBe(false);
  expect(server.search).not.toHaveBeenCalled();
});

const messageHit = (messageId: string) => ({
  type: 'email' as const,
  content: `matched in ${messageId}`,
  sender: '',
  senderId: '',
  sentAt: '',
  location: { type: 'email' as const, messageId },
});

const searchData = (
  messageIds: string[],
  extra: { nameHighlight?: string; senderHighlightTerms?: string[] } = {}
) => ({
  nameHighlight: extra.nameHighlight ?? null,
  senderHighlightTerms: extra.senderHighlightTerms ?? null,
  contentHitData: messageIds.length ? messageIds.map(messageHit) : null,
  source: 'service',
});

it('joins the hits a later page brings for a listed result into its row', async () => {
  server.search
    .mockReturnValueOnce(
      okAsync({
        results: [
          { type: 'email', id: 'thread', search: searchData(['m1', 'm2']) },
          {
            type: 'chat',
            id: 'chat',
            search: searchData([], { nameHighlight: 'name' }),
          },
        ],
        next_cursor: 'page-2',
      })
    )
    .mockReturnValueOnce(
      okAsync({
        results: [
          {
            type: 'email',
            id: 'thread',
            // m2 again: a hit two pages carry counts once.
            search: searchData(['m2', 'm3'], { senderHighlightTerms: ['ana'] }),
          },
          { type: 'chat', id: 'chat', search: searchData(['c1']) },
          { type: 'email', id: 'later', search: searchData(['m9']) },
        ],
        next_cursor: null,
      })
    );
  let data: () => WithSearch<EntityData>[] | undefined = () => undefined;
  let next: () => Promise<unknown> = async () => undefined;
  function List() {
    const query = useSearchSoupQuery(args);
    data = () => (query.isSuccess ? query.data : undefined);
    next = () => query.fetchNextPage();
    return null;
  }
  render(() => (
    <QueryClientProvider client={queryClient}>
      <List />
    </QueryClientProvider>
  ));
  await waitFor(() => expect(data()?.length).toBe(2));
  await next();
  await waitFor(() => expect(data()?.length).toBe(3));

  const rows = data() ?? [];
  expect(rows.map(({ id }) => id)).toEqual(['thread', 'chat', 'later']);
  const [thread, chat] = rows;
  expect(
    thread?.search.contentHitData?.map(
      (hit) => hit.location?.type === 'email' && hit.location.messageId
    )
  ).toEqual(['m1', 'm2', 'm3']);
  expect(thread?.search.senderHighlightTerms).toEqual(['ana']);
  // A chat matched by its name on one page and its content on the next.
  expect(chat?.search.nameHighlight).toBe('name');
  expect(chat?.search.contentHitData).toHaveLength(1);
});

it('does not suspend the view that shows it while its search is off or loading', async () => {
  server.search.mockReturnValue(
    ResultAsync.fromSafePromise(new Promise<never>(() => {}))
  );
  const [enabled, setEnabled] = createSignal(false);
  let suspended = 0;
  function Suspended() {
    suspended += 1;
    return null;
  }
  function Menu() {
    useSearchSoupQuery(args, () => ({ enabled: enabled() }));
    return null;
  }
  render(() => (
    <QueryClientProvider client={queryClient}>
      <Suspense fallback={<Suspended />}>
        <Menu />
      </Suspense>
    </QueryClientProvider>
  ));

  setEnabled(true);
  await waitFor(() => expect(server.search).toHaveBeenCalled());

  expect(suspended).toBe(0);
});
