import {
  type Client,
  CombinedError,
  type GraphQLRequest,
  makeOperation,
  type OperationContext,
  type OperationResult,
} from '@urql/core';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { makeSubject } from 'wonka';

const mocks = vi.hoisted(() => ({ client: vi.fn() }));

vi.mock('@app/lib/graphql-cache', () => ({
  normalizedCacheResultMetadata: () => undefined,
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupCacheHost: () => undefined,
  getGraphqlSoupClient: mocks.client,
}));
vi.mock('./soup-entity', () => ({
  graphqlSoupEntity: (record: unknown) => record,
  graphqlSoupRecordHasRow: () => true,
  graphqlSoupRecordListed: () => true,
  graphqlSoupRecordProperties: () => undefined,
}));
vi.mock('./active-queries', () => ({
  registerGraphqlSoupRevalidations: () => () => {},
}));
vi.mock('../grouped/api', () => ({
  makeGroupComparator: () => () => 0,
  resolveGroupMetaForKey: () => undefined,
}));

import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import type { GroupedSoupInitialInput } from '@service-storage/graphql/generated/graphql';
import {
  LiveQuery,
  withLiveQueryData,
} from '../../../graphql-cache/exchange/live-query';
import { createGraphqlGroupedSoupItemsQuery } from './grouped-items';

beforeEach(() => {
  queryClient.clear();
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    userId: 'viewer',
    authenticated: true,
  });
});

function fixture() {
  const executions: Array<
    (result: Partial<OperationResult> & { liveData?: unknown }) => void
  > = [];
  mocks.client.mockReturnValue({
    executeQuery(request: GraphQLRequest, context: Partial<OperationContext>) {
      const subject = makeSubject<OperationResult>();
      const operation = makeOperation('query', request, {
        url: 'https://test.invalid/graphql',
        requestPolicy: 'cache-and-network',
        ...context,
      });
      executions.push(({ liveData, ...result }) => {
        const next: OperationResult = {
          operation,
          stale: false,
          hasNext: false,
          ...result,
        };
        subject.next(
          liveData !== undefined ? withLiveQueryData(next, liveData) : next
        );
      });
      return subject.source;
    },
  } as unknown as Client);
  const [input, setInput] = createSignal<GroupedSoupInitialInput>({
    groupBy: { field: 'PROPERTY', propertyDefinitionId: 'priority' },
    limit: 100,
    filters: {},
  });
  const root = createRoot((dispose) => ({
    dispose,
    query: createGraphqlGroupedSoupItemsQuery(input, () => ({
      enabled: true,
      // Retained data must not be mistaken for a hit for changed filters.
      keepPreviousData: true,
    })),
  }));
  const publish = (result: Partial<OperationResult> & { liveData?: unknown }) =>
    executions[executions.length - 1](result);
  return {
    ...root,
    setInput,
    publish,
    publishLive(view: LiveQuery, error?: CombinedError) {
      publish({ data: view.snapshot, error, liveData: view.data });
    },
    fail: (error: CombinedError) => publish({ error }),
    cache(empty = false, error?: CombinedError, stale = true) {
      publish({
        stale,
        error,
        data: {
          user: {
            id: 'viewer',
            groupSoup: {
              bins: empty
                ? []
                : [
                    {
                      key: 'high',
                      totalCount: 1,
                      nextCursor: null,
                      items: [
                        {
                          __typename: 'GraphqlSoupDocument',
                          id: 'task',
                          type: 'document',
                        },
                      ],
                    },
                  ],
            },
          },
        },
      });
    },
  };
}

const disconnected = () =>
  new CombinedError({ networkError: new TypeError('Failed to fetch') });

describe('grouped Soup transport failures', () => {
  it.each([false, true])(
    'retains a usable cached page (empty=%s) after a failed refresh',
    async (empty) => {
      const f = fixture();
      try {
        await vi.waitFor(() => f.cache(empty));
        const cached = f.query.data();
        expect(cached?.entities.length).toBe(empty ? 0 : 1);
        f.fail(disconnected());
        expect(f.query.data()).toBe(cached);
        expect(f.query.error()).toBeUndefined();
        expect(f.query.isLoading()).toBe(false);
      } finally {
        f.dispose();
      }
    }
  );

  it('surfaces an initial failure until a delayed cache hit arrives', async () => {
    const f = fixture();
    try {
      const error = disconnected();
      await vi.waitFor(() => f.fail(error));
      expect(f.query.error()).toBe(error);
      expect(f.query.data()).toBeUndefined();
      f.cache(false, error);
      expect(f.query.data()?.entities).toHaveLength(1);
      expect(f.query.error()).toBeUndefined();
    } finally {
      f.dispose();
    }
  });

  it('does not hide a new filter failure using previous-query data', async () => {
    const f = fixture();
    try {
      await vi.waitFor(() => f.cache());
      const error = disconnected();
      f.setInput((input) => ({ ...input, limit: 50 }));
      await vi.waitFor(() => f.fail(error));
      expect(f.query.error()).toBe(error);
      f.cache();
      f.fail(error);
      expect(f.query.error()).toBeUndefined();
    } finally {
      f.dispose();
    }
  });

  it.each([
    new CombinedError({ graphQLErrors: ['Access denied'] }),
    new CombinedError({
      graphQLErrors: ['Resolver failed'],
      networkError: new TypeError('Failed to fetch'),
    }),
    ...[401, 403, 500].map(
      (status) =>
        new CombinedError({
          networkError: new Error('HTTP error'),
          response: new Response(null, { status }),
        })
    ),
  ])('preserves server errors even with cached data: %s', async (error) => {
    const f = fixture();
    try {
      await vi.waitFor(() => f.cache());
      f.fail(error);
      expect(f.query.error()).toBe(error);
    } finally {
      f.dispose();
    }
  });

  it.each([
    {
      label: 'partial viewer payload with GraphQL error',
      data: { user: { id: 'viewer' } },
      error: new CombinedError({ graphQLErrors: ['Resolver failed'] }),
    },
    {
      label: 'viewer payload without groupSoup or error',
      data: { user: { id: 'viewer' } },
      error: undefined,
    },
    {
      label: 'viewer payload with null groupSoup',
      data: { user: { id: 'viewer', groupSoup: null } },
      error: undefined,
    },
  ])(
    'surfaces a list error instead of throwing for $label, and recovers on refresh',
    async ({ data, error }) => {
      const f = fixture();
      try {
        await vi.waitFor(() =>
          expect(() => f.publish({ data, error })).not.toThrow()
        );
        expect(f.query.data()).toBeUndefined();
        expect(f.query.hasPageData()).toBe(false);
        expect(f.query.error()).toBeInstanceOf(CombinedError);

        const refresh = f.query.refresh();
        f.cache(false, undefined, false);
        await refresh;
        expect(f.query.error()).toBeUndefined();
        expect(f.query.hasPageData()).toBe(true);
        expect(f.query.data()?.entities).toHaveLength(1);
      } finally {
        f.dispose();
      }
    }
  );

  it('surfaces a list error instead of throwing when a live-query update strips groupSoup', async () => {
    const f = fixture();
    try {
      const view = new LiveQuery({
        user: {
          id: 'viewer',
          groupSoup: {
            bins: [
              {
                key: 'high',
                totalCount: 1,
                nextCursor: null,
                items: [
                  {
                    __typename: 'GraphqlSoupDocument',
                    id: 'task',
                    type: 'document',
                  },
                ],
              },
            ],
          },
        },
      });
      await vi.waitFor(() => f.publishLive(view));
      expect(f.query.data()?.entities).toHaveLength(1);
      expect(f.query.hasPageData()).toBe(true);

      expect(() => view.replace({ user: { id: 'viewer' } })).not.toThrow();
      expect(f.query.data()).toBeUndefined();
      expect(f.query.hasPageData()).toBe(false);
      expect(f.query.error()).toBeInstanceOf(CombinedError);
    } finally {
      f.dispose();
    }
  });
});
