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
// as the real ones do for the one thing under test: whether the request has a
// GraphQL translation. A list without one has no input and never fetches.
type ListArgs = Accessor<{ params: object; body: object; groupBy?: object }>;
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
vi.mock('./graphql/items', async () => {
  const { makeGraphqlSoupInput } =
    await vi.importActual<typeof import('./graphql/ast')>('./graphql/ast');
  return {
    createGraphqlSoupAstItemsQuery: (args: ListArgs) =>
      graphqlList(() => {
        try {
          makeGraphqlSoupInput(args() as never);
          return true;
        } catch {
          return false;
        }
      }),
  };
});
vi.mock('./graphql/grouped-items', async () => {
  const { makeGraphqlGroupedSoupInput } =
    await vi.importActual<typeof import('./graphql/ast')>('./graphql/ast');
  return {
    createGraphqlGroupedSoupAstItemsQuery: (args: ListArgs) =>
      graphqlList(() => {
        if (!args().groupBy) return false;
        try {
          makeGraphqlGroupedSoupInput(args() as never);
          return true;
        } catch {
          return false;
        }
      }),
  };
});
// The app client also sets up persistence and devtools, which these lists do
// not use.
const client = vi.hoisted(() => ({ current: undefined as unknown }));
vi.mock('../client', () => ({
  get queryClient() {
    return client.current;
  },
}));
// Row mapping reaches the entity renderers, which jsdom cannot load; no row
// arrives here anyway.
vi.mock('@queries/soup/transform-utils', () => ({
  isDisplayableSoupItem: () => true,
  mapApiSoupItemToEntity: (item: { data: unknown }) => item.data,
  mapSoupPageToEntityList: () => [],
}));
vi.mock('./graphql/feed-inserts', () => ({
  canInsertIntoSoupFeeds: () => true,
  insertIntoMissingSoupFeeds: async () => undefined,
}));

import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { updateSoupForNotification } from '../notification/notification-soup';
import { refetchSoupEntity } from './cache';
import { type SoupAstItemsQueryArgs, useSoupAstItemsQuery } from './items';

const restSoupRequests = () =>
  requests.urls.filter(
    (url) => /\/items\/soup(\/|\?|$)/.test(url) && !url.includes('/graphql')
  );

/** Lists a session mounts: the usual shapes and the shapes GraphQL Soup
 * cannot translate, which used to read REST instead. */
const LISTS: [string, SoupAstItemsQueryArgs][] = [
  ['a flat list', { params: { sort_method: 'updated_at' }, body: {} }],
  [
    'a grouped list',
    {
      params: { sort_method: 'updated_at' },
      body: {},
      groupBy: { type: 'entity_type' },
    },
  ],
  ['a frecency-sorted list', { params: { sort_method: 'frecency' }, body: {} }],
  [
    'a grouped notified list',
    {
      params: { sort_method: 'notified_at' },
      body: {},
      groupBy: { type: 'entity_type' },
    },
  ],
  [
    'a grouped mail list',
    {
      params: { sort_method: 'viewed_updated' },
      body: { emailView: 'inbox' },
      groupBy: { type: 'project' },
    },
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
    const queries: ReturnType<typeof useSoupAstItemsQuery>[] = [];
    const view = render(() => (
      <QueryClientProvider client={queryClient}>
        {(() => {
          for (const [, args] of LISTS)
            queries.push(useSoupAstItemsQuery(() => args));
          return null;
        })()}
      </QueryClientProvider>
    ));
    try {
      refetchSoupEntity('doc-1', 'document', { refreshGraphql: true });
      refetchSoupEntity('doc-2', 'document', { ownTouch: true });
      updateSoupForNotification(NOTIFICATION);

      // A list that GraphQL cannot translate shows its error state.
      await waitFor(() => {
        for (const [index, [name, args]] of LISTS.entries()) {
          const translates = index < 2;
          expect(queries[index].error === null, name).toBe(translates);
          if (!translates)
            expect(queries[index].error?.message, name).not.toContain(
              JSON.stringify(args.body)
            );
        }
      });
      expect(restSoupRequests()).toEqual([]);
    } finally {
      view.unmount();
    }
  });
});
