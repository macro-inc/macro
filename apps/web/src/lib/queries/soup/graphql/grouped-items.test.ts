import type { GraphqlEntityFilterAst } from '@service-storage/graphql/generated/graphql';
import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({ query: vi.fn() }));
vi.mock('@app/lib/urql-solid', () => ({ createUrqlQuery: mocks.query }));
vi.mock('@app/lib/graphql-cache', () => ({
  normalizedCacheResultMetadata: (result: { metadata: unknown }) =>
    result.metadata,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({}),
  getGraphqlSoupCacheHost: () => undefined,
}));
vi.mock('./grouped-projection', () => ({
  createGraphqlGroupedSoupProjection:
    (source: () => { data: unknown } | undefined) => () =>
      source()?.data,
}));
vi.mock('./active-queries', () => ({
  registerGraphqlSoupRevalidations: () => () => {},
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

import type { UrqlQueryRefetchOptions } from '@app/lib/urql-solid';
import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { createGraphqlGroupedSoupItemsQuery } from './grouped-items';
import { hideGraphqlSoupEntitiesAsDone } from './optimistic-done';

beforeEach(() => {
  queryClient.clear();
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    userId: 'viewer',
    authenticated: true,
  });
});

// A list that reads only seen and unseen rows hides rows marked done.
const ACTIVE_ONLY: GraphqlEntityFilterAst = {
  emailFilter: {
    tree: {
      or: {
        left: { literal: { notificationState: 'UNSEEN' } },
        right: { literal: { notificationState: 'SEEN' } },
      },
    },
  },
};

function fixture(filters: GraphqlEntityFilterAst = {}) {
  const network = { entities: [{ id: 'server-row' }] };
  const refetch = vi.fn<(options?: UrqlQueryRefetchOptions) => Promise<void>>(
    async () => {}
  );
  mocks.query.mockImplementation(
    (options: () => { select: (data: unknown) => unknown }) => ({
      data: options().select({
        user: { id: 'viewer', groupSoup: { bins: [] } },
        data: network,
      }),
      error: undefined,
      refetch,
    })
  );
  const root = createRoot((dispose) => ({
    dispose,
    query: createGraphqlGroupedSoupItemsQuery(
      () => ({ groupBy: { field: 'DATE' }, filters }),
      () => ({ enabled: true })
    ),
  }));
  return { ...root, network, refetch };
}

it('scopes the recovery trace to the grouped reread', async () => {
  const f = fixture();
  const entered = vi.fn();
  const trace = {
    run<T>(work: () => T): T {
      entered();
      return work();
    },
  };
  const request = Promise.withResolvers<void>();
  f.refetch.mockReturnValueOnce(request.promise);
  try {
    const refresh = f.query.refresh(trace);
    expect(f.refetch.mock.calls[0]?.[0]).toMatchObject({
      requestPolicy: 'network-only',
      throwOnError: true,
    });
    const context =
      f.refetch.mock.calls[0]?.[0]?.context?.[TRACE_PARENT_CONTEXT_KEY];
    context?.run(() => {});
    context?.run(() => {});
    expect(entered).toHaveBeenCalledTimes(2);
    request.resolve();
    await refresh;
    context?.run(() => {});
    expect(entered).toHaveBeenCalledTimes(2);
  } finally {
    f.dispose();
  }
});

describe('grouped pending done filtering', () => {
  it('hides done rows from a list that excludes them and restores them on undo', async () => {
    const f = fixture(ACTIVE_ONLY);
    const data = f.network;
    const overlay = hideGraphqlSoupEntitiesAsDone({
      entityIds: data.entities.map(({ id }) => id),
      notificationIds: [],
    });
    try {
      await vi.waitFor(() => {
        expect(f.query.data()?.entities).toEqual([]);
      });
      overlay.release();
      await vi.waitFor(() => {
        expect(f.query.data()).toBe(data);
      });
    } finally {
      overlay.release();
      f.dispose();
    }
  });

  it('restores a removed row immediately on Undo', async () => {
    const f = fixture(ACTIVE_ONLY);
    const data = f.network;
    const id = data.entities[0].id;
    const overlay = hideGraphqlSoupEntitiesAsDone({
      entityIds: [id],
      notificationIds: [],
    });
    try {
      await vi.waitFor(() => expect(f.query.data()?.entities).toEqual([]));
      data.entities.length = 0; // The server source has caught up with Done.
      overlay.setDone(false);
      await vi.waitFor(() =>
        expect(f.query.data()?.entities.map((e) => e.id)).toEqual([id])
      );
      expect(data.entities).toEqual([]); // Undo never writes back into the source.
    } finally {
      overlay.release();
      f.dispose();
    }
  });

  it('updates the done indicator of a list that includes done rows without removing the row', async () => {
    const f = fixture();
    const entity = Object.assign(f.network.entities[0], {
      type: 'email',
      done: false,
    });
    const overlay = hideGraphqlSoupEntitiesAsDone({
      entityIds: [entity.id],
      notificationIds: [],
    });
    try {
      await vi.waitFor(() =>
        expect(f.query.data()?.entities[0]).toMatchObject({
          id: entity.id,
          done: true,
        })
      );
      expect(entity.done).toBe(false);
      overlay.setDone(false);
      await vi.waitFor(() =>
        expect(f.query.data()?.entities[0]).toMatchObject({
          id: entity.id,
          done: false,
        })
      );
    } finally {
      overlay.release();
      f.dispose();
    }
  });
});
