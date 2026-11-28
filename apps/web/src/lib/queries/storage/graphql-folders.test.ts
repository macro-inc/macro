import { createClient, fetchExchange } from '@urql/core';
import { createRoot } from 'solid-js';
import { expect, it, vi } from 'vitest';
import {
  createGraphqlFoldersQuery,
  publishGraphqlFolderEffects,
} from './graphql-folders';

const mocks = vi.hoisted(() => ({ client: vi.fn() }));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: mocks.client,
}));
vi.mock('@queries/auth/account-scope', () => ({
  queryAccountSession: () => 0,
}));

type FolderEffect = Parameters<typeof publishGraphqlFolderEffects>[0][number];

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

it('publishes a folder copy and its descendants to Drive without reading the catalog', async () => {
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
      exchanges: [fetchExchange],
      fetch,
    })
  );
  const [query, dispose] = createRoot(
    (dispose) => [createGraphqlFoldersQuery(), dispose] as const
  );
  try {
    await vi.waitFor(() => expect(query.data).toEqual([]));
    publishGraphqlFolderEffects([
      copiedFolder('copy', null),
      copiedFolder('child', 'copy'),
    ]);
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
