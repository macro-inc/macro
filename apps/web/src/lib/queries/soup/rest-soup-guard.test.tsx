import type { UnifiedNotification } from '@notifications/types';
import { render, waitFor } from '@solidjs/testing-library';
import type { Accessor } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';

// Every storage-service request goes through `fetchWithToken`; the Soup REST
// routes are `/items/soup`, `/items/soup/ast` and `/items/soup/ast/grouped`.
const requests = vi.hoisted(() => ({ urls: [] as string[] }));
vi.mock('@core/util/fetchWithToken', async () => {
  const { err } = await import('neverthrow');
  return {
    fetchWithToken: vi.fn(async (url: string) => {
      requests.urls.push(url);
      return err([{ code: 'NETWORK_ERROR', message: 'offline in tests' }]);
    }),
  };
});

// The GraphQL list bindings need a live urql client; these stand-ins answer
// as the real ones do for the one thing under test: whether the list has an
// input. A list without one never fetches.
function graphqlList(translates: () => boolean) {
  return {
    data: () => undefined,
    error: () => undefined,
    fetchError: () => undefined,
    isSupported: translates,
    isEnabled: () => false,
    isLoading: () => false,
    isFetching: () => false,
    isFetchingNextPage: () => false,
    isFetchNextPageError: () => false,
    isPlaceholderData: () => false,
    hasNextPage: () => false,
    hasPageData: () => false,
    fetchNextPage: async () => undefined,
    resetToInitialPage: () => undefined,
    refresh: async () => undefined,
  };
}
vi.mock('./graphql/items', () => ({
  createGraphqlSoupItemsQuery: (input: Accessor<unknown>) =>
    graphqlList(() => input() !== undefined),
}));
vi.mock('./graphql/grouped-items', () => ({
  createGraphqlGroupedSoupItemsQuery: (input: Accessor<unknown>) =>
    graphqlList(() => input() !== undefined),
}));
// The app client also sets up persistence and devtools, which these lists do
// not use.
const client = vi.hoisted(() => ({ current: undefined as unknown }));
vi.mock('../client', () => ({
  get queryClient() {
    return client.current;
  },
}));
vi.mock('./graphql/feed-inserts', () => ({
  canInsertIntoSoupFeeds: () => true,
  insertIntoMissingSoupFeeds: async () => undefined,
}));

import { soupInputFromQuery } from '@app/features/next-soup/filters/filter-store/compile-graphql';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { updateSoupForNotification } from '../notification/notification-soup';
import { refetchSoupEntity } from './cache';
import { type SoupItemsInput, useSoupItemsQuery } from './items';

const restSoupRequests = () =>
  requests.urls.filter(
    (url) => /\/items\/soup(\/|\?|$)/.test(url) && !url.includes('/graphql')
  );

/** Lists a session mounts: the usual shapes, and inputs GraphQL Soup cannot
 * read, which once read REST instead. */
const LISTS: [string, () => SoupItemsInput][] = [
  ['a flat list', () => ({ sortMethod: 'UPDATED_AT', filters: {} })],
  [
    'a grouped list',
    () => ({
      groupBy: { field: 'ENTITY_TYPE' },
      sortMethod: 'UPDATED_AT',
      filters: {},
    }),
  ],
  [
    'an oldest-first touched list',
    () =>
      soupInputFromQuery(
        {},
        { limit: 20, sort: { method: 'TOUCHED_BY_ME', direction: 'ASC' } }
      ).initial,
  ],
  [
    'an oldest-first notified list',
    () =>
      soupInputFromQuery(
        {},
        { limit: 20, sort: { method: 'NOTIFIED_AT', direction: 'ASC' } }
      ).initial,
  ],
];

const NOTIFICATION = {
  id: 'notification-1',
  entity_id: 'chat-1',
  entity_type: 'chat',
  created_at: '2026-01-01T00:00:00.000Z',
  state: 'unseen',
  notification_metadata: { tag: 'item_shared_user', content: {} },
} as unknown as UnifiedNotification;

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});
client.current = queryClient;

afterEach(() => {
  requests.urls.length = 0;
  queryClient.clear();
});

describe('Soup lists never read the REST Soup routes', () => {
  it('in a session that mounts every list shape and writes entities', async () => {
    const queries: ReturnType<typeof useSoupItemsQuery>[] = [];
    const view = render(() => (
      <QueryClientProvider client={queryClient}>
        {(() => {
          for (const [, input] of LISTS) queries.push(useSoupItemsQuery(input));
          return null;
        })()}
      </QueryClientProvider>
    ));
    try {
      refetchSoupEntity('doc-1', 'document', { refreshGraphql: true });
      refetchSoupEntity('doc-2', 'document', { ownTouch: true });
      updateSoupForNotification(NOTIFICATION);

      // A list whose input GraphQL cannot read shows its error state.
      await waitFor(() => {
        for (const [index, [name]] of LISTS.entries())
          expect(queries[index].error === null, name).toBe(index < 2);
      });
      expect(restSoupRequests()).toEqual([]);
    } finally {
      view.unmount();
    }
  });
});
