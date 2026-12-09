import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import { driveFoldersNetworkExchange } from '@service-storage/drive-folders-network';
import { cacheExchange, createClient, fetchExchange } from '@urql/core';
import { createRoot } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import {
  createGraphqlFoldersQuery,
  publishGraphqlFolderEffects,
  refreshActiveGraphqlFoldersQueries,
} from './graphql-folders';

const mocks = vi.hoisted(() => ({ client: vi.fn() }));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: mocks.client,
}));
vi.mock('@queries/auth/account-scope', () => ({
  queryAccountSession: () => 0,
}));

type FolderEffect = Parameters<typeof publishGraphqlFolderEffects>[0][number];

beforeEach(async () => {
  await cacheSessionGeneration.transition(async () => {});
});

function copiedFolder(id: string, parentId: string | null): FolderEffect {
  const date = '2026-01-01T00:00:00Z';
  return {
    __typename: 'GraphqlSoupProject',
    id,
    entityType: 'PROJECT',
    isFavorited: false,
    displayName: id,
    projectName: id,
    ownerId: 'viewer',
    parentId,
    initiativeId: null,
    appearance: null,
    createdAt: date,
    updatedAt: date,
    viewedAt: null,
    deletedAt: null,
    frecencyScore: null,
    cacheProjection: null,
    notifications: [],
    properties: [],
  };
}

function serveCatalog() {
  const fetch = vi.fn(
    async () =>
      new Response(
        JSON.stringify({ data: { user: { id: 'viewer', folders: [] } } }),
        { headers: { 'content-type': 'application/json' } }
      )
  );
  mocks.client.mockReturnValue(
    createClient({
      url: 'http://fixture.invalid/graphql',
      exchanges: [cacheExchange, driveFoldersNetworkExchange, fetchExchange],
      fetch,
    })
  );
  return fetch;
}

function mountCatalog() {
  return createRoot(
    (dispose) => [createGraphqlFoldersQuery(), dispose] as const
  );
}

it('publishes a folder copy and its descendants to Drive without reading the catalog', async () => {
  const fetch = serveCatalog();
  const [query, dispose] = createRoot(
    (dispose) => [createGraphqlFoldersQuery(), dispose] as const
  );
  try {
    await vi.waitFor(() => expect(query.data).toEqual([]));
    publishGraphqlFolderEffects(
      [copiedFolder('copy', null), copiedFolder('child', 'copy')],
      cacheSessionGeneration.capture()
    );
    await vi.waitFor(() =>
      expect(query.data).toEqual([
        expect.objectContaining({ id: 'copy', parentId: null }),
        expect.objectContaining({ id: 'child', parentId: 'copy' }),
      ])
    );
    expect(fetch).toHaveBeenCalledOnce();
  } finally {
    dispose();
  }
});

it('shares copied rows with a second view when it can only read the cached catalog', async () => {
  const fetch = serveCatalog();
  const [first, disposeFirst] = mountCatalog();
  try {
    await vi.waitFor(() => expect(first.data).toEqual([]));
    publishGraphqlFolderEffects(
      [copiedFolder('copy', null)],
      cacheSessionGeneration.capture()
    );
    fetch.mockRejectedValue(new TypeError('offline'));
    const [second, disposeSecond] = mountCatalog();
    try {
      await vi.waitFor(() =>
        expect(second.data?.map(({ id }) => id)).toEqual(['copy'])
      );
    } finally {
      disposeSecond();
    }
  } finally {
    disposeFirst();
  }
});

it('retires a copied folder when a later authoritative catalog omits it', async () => {
  const fetch = serveCatalog();
  const [query, dispose] = mountCatalog();
  try {
    await vi.waitFor(() => expect(query.data).toEqual([]));
    publishGraphqlFolderEffects(
      [copiedFolder('copy', null)],
      cacheSessionGeneration.capture()
    );
    await vi.waitFor(() =>
      expect(query.data?.map(({ id }) => id)).toEqual(['copy'])
    );
    await refreshActiveGraphqlFoldersQueries(Telemetry.captureContext());
    await vi.waitFor(() => expect(query.data).toEqual([]));
    expect(fetch).toHaveBeenCalledTimes(2);
  } finally {
    dispose();
  }
});

it('retires catalog overlays and rejects late effects when permissions change', async () => {
  serveCatalog();
  const [query, dispose] = mountCatalog();
  try {
    await vi.waitFor(() => expect(query.data).toEqual([]));
    const previous = cacheSessionGeneration.capture();
    publishGraphqlFolderEffects([copiedFolder('copy', null)], previous);
    await vi.waitFor(() =>
      expect(query.data?.map(({ id }) => id)).toEqual(['copy'])
    );
    await cacheSessionGeneration.transition(async () => {});
    publishGraphqlFolderEffects([copiedFolder('late', null)], previous);
    await vi.waitFor(() => expect(query.data).toEqual([]));
  } finally {
    dispose();
  }
});
