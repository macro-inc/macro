import { err, errAsync, ok, okAsync } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  metadata: vi.fn(),
  edit: vi.fn(),
  removeHistory: vi.fn(),
  mutation: vi.fn(),
  refresh: vi.fn(),
  resources: vi.fn(),
  removeDeleted: vi.fn(),
  duplicateDatabase: vi.fn(),
  deleteRecords: vi.fn(),
  host: undefined as { deleteRecords: () => Promise<unknown> } | undefined,
  accountSession: 0,
}));
vi.mock('@app/lib/analytics', () => ({ analytics: { track: vi.fn() } }));
vi.mock('@queries/auth/account-scope', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/auth/account-scope')>()),
  queryAccountSession: () => mocks.accountSession,
}));
vi.mock('@queries/history/history', () => ({
  removeHistoryItem: mocks.removeHistory,
}));
vi.mock('@queries/storage/databases', () => ({
  duplicateDatabase: mocks.duplicateDatabase,
}));
vi.mock('@queries/storage/deleted', () => ({
  getDeletedTree: () => ({ itemMap: {} }),
  optimisticallyRemoveDeletedItem: mocks.removeDeleted,
}));
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: mocks.refresh,
  getUnmaintainedGraphqlSoupRevalidations: () => [],
}));
vi.mock('@service-storage/util/refetchResources', () => ({
  refetchResources: mocks.resources,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getEntityGraphqlClient: () => ({ mutation: mocks.mutation }),
  // No live cache unless a test sets one: entity writes read lists after
  // they commit.
  getGraphqlCacheHost: () => mocks.host,
}));
vi.mock('@service-storage/client', () => ({
  storageServiceClient: {
    getDocumentMetadata: mocks.metadata,
    editDocument: mocks.edit,
    projects: {
      getProject: mocks.metadata,
    },
  },
}));
vi.mock('@service-cognition/client', () => ({
  cognitionApiServiceClient: {
    getChat: mocks.metadata,
  },
}));

import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { trashEntity } from '@queries/storage/entity-mutations';
import { getOperationAST } from 'graphql';
import {
  canDuplicateItemType,
  copyItem,
  deleteItem,
  permanentlyDelete,
  revertDelete,
} from './itemOperations';

beforeEach(() => {
  vi.resetAllMocks();
  mocks.accountSession = 0;
  mocks.host = undefined;
  mocks.metadata.mockResolvedValue(ok({ userAccessLevel: 'owner' }));
  mocks.edit.mockResolvedValue(ok(undefined));
  mocks.removeHistory.mockResolvedValue(true);
  mocks.refresh.mockResolvedValue(undefined);
  mocks.mutation.mockImplementation((document) => ({
    toPromise: async () => {
      const operation = getOperationAST(document)?.name?.value ?? '';
      const field = operation[0].toLowerCase() + operation.slice(1);
      return {
        data: {
          [field]: {
            results: [{ __typename: 'GraphqlMutationSuccess', effects: [] }],
          },
        },
      };
    },
  }));
});

function variables() {
  return mocks.mutation.mock.calls[0][1];
}

describe('entity callers', () => {
  it.each(['document', 'chat', 'project'] as const)(
    'trashes/restores/permanently deletes %s through GraphQL',
    async (itemType) => {
      expect(await deleteItem({ itemType, id: 'source' })).toBe(true);
      expect(await revertDelete({ itemType, id: 'source' })).toBe(true);
      expect(await permanentlyDelete({ itemType, id: 'source' })).toBe(true);
      expect(
        mocks.mutation.mock.calls.map(
          ([doc]) => getOperationAST(doc)?.name?.value
        )
      ).toEqual([
        'TrashEntities',
        'RestoreEntities',
        'DeleteEntitiesPermanently',
      ]);
    }
  );

  it('keeps non-owner deletion as a history removal', async () => {
    mocks.metadata.mockResolvedValue(ok({ userAccessLevel: 'edit' }));
    expect(await deleteItem({ itemType: 'document', id: 'shared' })).toBe(true);
    expect(mocks.removeHistory).toHaveBeenCalledWith('document', 'shared');
    expect(mocks.mutation).not.toHaveBeenCalled();
  });

  it('drops the cached copy of a document the server no longer has', async () => {
    mocks.metadata.mockResolvedValue(
      err([{ code: 'NOT_FOUND', message: 'Resource not found' }])
    );
    mocks.deleteRecords.mockResolvedValue({ affected: [] });
    mocks.host = { deleteRecords: mocks.deleteRecords };
    const acknowledgements: Promise<boolean>[] = [];
    const deleted = await deleteItem(
      { itemType: 'document', id: 'gone' },
      {
        onDispatched: vi.fn(),
        onAcknowledged: (ready) => acknowledgements.push(ready),
      }
    );
    expect(deleted).toBe(true);
    expect(mocks.deleteRecords).toHaveBeenCalledWith([
      'GraphqlSoupDocument:gone',
    ]);
    expect(await Promise.all(acknowledgements)).toEqual([true]);
    // The lists the cache does not maintain read again.
    expect(mocks.refresh).toHaveBeenCalledWith({ unmaintainedOnly: true });
    expect(mocks.removeHistory).not.toHaveBeenCalled();
    expect(mocks.mutation).not.toHaveBeenCalled();
  });

  it('reads every list again for a missing document when there is no live cache', async () => {
    mocks.metadata.mockResolvedValue(
      err([{ code: 'NOT_FOUND', message: 'Resource not found' }])
    );
    const acknowledgements: Promise<boolean>[] = [];
    const deleted = await deleteItem(
      { itemType: 'document', id: 'gone' },
      {
        onDispatched: vi.fn(),
        onAcknowledged: (ready) => acknowledgements.push(ready),
      }
    );
    expect(deleted).toBe(true);
    expect(await Promise.all(acknowledgements)).toEqual([true]);
    expect(mocks.refresh).toHaveBeenCalledWith({
      unmaintainedOnly: false,
      throwOnError: true,
    });
    expect(mocks.removeHistory).not.toHaveBeenCalled();
    expect(mocks.mutation).not.toHaveBeenCalled();
  });

  it('drops nothing when the cache is replaced during the access read', async () => {
    const missing = err([{ code: 'NOT_FOUND', message: 'Resource not found' }]);
    const access = Promise.withResolvers<typeof missing>();
    mocks.metadata.mockReturnValue(access.promise);
    mocks.host = { deleteRecords: mocks.deleteRecords };
    const deleting = deleteItem({ itemType: 'document', id: 'gone' });
    await cacheSessionGeneration.transition(async () => {});
    access.resolve(missing);
    await expect(deleting).resolves.toBe(false);
    expect(mocks.deleteRecords).not.toHaveBeenCalled();
  });

  it('fails the delete when the cache will not drop a missing document', async () => {
    mocks.metadata.mockResolvedValue(
      err([{ code: 'GONE', message: 'Resource deleted' }])
    );
    mocks.deleteRecords.mockRejectedValue(new Error('engine closed'));
    mocks.host = { deleteRecords: mocks.deleteRecords };
    expect(await deleteItem({ itemType: 'document', id: 'gone' })).toBe(false);
    expect(mocks.removeHistory).not.toHaveBeenCalled();
  });

  it('fails the delete when the access read fails for another reason', async () => {
    mocks.metadata.mockResolvedValue(
      err([{ code: 'SERVER_ERROR', message: 'Internal server error' }])
    );
    expect(await deleteItem({ itemType: 'document', id: 'mine' })).toBe(false);
    expect(mocks.removeHistory).not.toHaveBeenCalled();
    expect(mocks.mutation).not.toHaveBeenCalled();
  });

  it('removes a refused document from history and drops its stale copy', async () => {
    mocks.metadata.mockResolvedValue(
      err([{ code: 'FORBIDDEN', message: 'Forbidden' }])
    );
    mocks.deleteRecords.mockResolvedValue({ affected: [] });
    mocks.host = { deleteRecords: mocks.deleteRecords };
    expect(await deleteItem({ itemType: 'document', id: 'lost' })).toBe(true);
    expect(mocks.removeHistory).toHaveBeenCalledWith('document', 'lost');
    expect(mocks.deleteRecords).toHaveBeenCalledWith([
      'GraphqlSoupDocument:lost',
    ]);
    expect(mocks.mutation).not.toHaveBeenCalled();
  });

  it('keeps the cached copy of a refused document when history removal fails', async () => {
    mocks.metadata.mockResolvedValue(
      err([{ code: 'UNAUTHORIZED', message: 'Unauthorized access' }])
    );
    mocks.removeHistory.mockResolvedValue(false);
    mocks.host = { deleteRecords: mocks.deleteRecords };
    expect(await deleteItem({ itemType: 'document', id: 'lost' })).toBe(false);
    expect(mocks.deleteRecords).not.toHaveBeenCalled();
  });

  it('treats a trash refused for a document the server no longer has as done', async () => {
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        data: {
          trashEntities: {
            results: [
              {
                __typename: 'GraphqlMutationError',
                errorCode: 'FORBIDDEN',
                message: 'Forbidden',
              },
            ],
          },
        },
      }),
    });
    mocks.metadata.mockResolvedValue(
      err([{ code: 'NOT_FOUND', message: 'Resource not found' }])
    );
    mocks.deleteRecords.mockResolvedValue({ affected: [] });
    mocks.host = { deleteRecords: mocks.deleteRecords };
    await expect(
      trashEntity({ type: 'DOCUMENT', id: 'gone' })
    ).resolves.toBeUndefined();
    expect(mocks.deleteRecords).toHaveBeenCalledWith([
      'GraphqlSoupDocument:gone',
    ]);
  });

  it('still fails a trash refused for a document the server has', async () => {
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        data: {
          trashEntities: {
            results: [
              {
                __typename: 'GraphqlMutationError',
                errorCode: 'FORBIDDEN',
                message: 'Forbidden',
              },
            ],
          },
        },
      }),
    });
    mocks.metadata.mockResolvedValue(ok({ userAccessLevel: 'view' }));
    mocks.host = { deleteRecords: mocks.deleteRecords };
    await expect(
      trashEntity({ type: 'DOCUMENT', id: 'shared' })
    ).rejects.toThrow();
    expect(mocks.deleteRecords).not.toHaveBeenCalled();
  });

  it('does not send a delete after a login changes during the access lookup', async () => {
    const owner = ok({ userAccessLevel: 'owner' });
    const access = Promise.withResolvers<typeof owner>();
    mocks.metadata.mockReturnValue(access.promise);
    const deleting = deleteItem({ itemType: 'document', id: 'source' });
    mocks.accountSession++;
    access.resolve(owner);
    await expect(deleting).resolves.toBe(false);
    expect(mocks.mutation).not.toHaveBeenCalled();
    expect(mocks.removeHistory).not.toHaveBeenCalled();
  });

  it('opens the new document identity returned by duplicate effects', async () => {
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        data: {
          duplicateEntities: {
            results: [
              {
                __typename: 'GraphqlMutationSuccess',
                effects: [
                  {
                    __typename: 'SoupUpdated',
                    item: { __typename: 'GraphqlSoupDocument', id: 'new-copy' },
                  },
                ],
              },
            ],
          },
        },
      }),
    });
    expect(
      await copyItem({ itemType: 'document', id: 'source', name: 'Original' })
    ).toBe('new-copy');
    expect(variables()).toEqual({
      inputs: [
        {
          entity: { type: 'DOCUMENT', id: 'source' },
          displayName: 'Original copy',
        },
      ],
    });
  });

  it('does not duplicate legacy chats', async () => {
    expect(canDuplicateItemType('chat')).toBe(false);
    expect(
      await copyItem({ itemType: 'chat', id: 'source', name: 'Original' })
    ).toBeNull();
    expect(mocks.mutation).not.toHaveBeenCalled();
  });

  it('duplicates a database through its own route, named like documents', async () => {
    mocks.duplicateDatabase.mockReturnValue(okAsync('database-copy'));

    expect(canDuplicateItemType('database')).toBe(true);
    expect(
      await copyItem({ itemType: 'database', id: 'source', name: 'Plans' })
    ).toBe('database-copy');

    expect(mocks.duplicateDatabase).toHaveBeenCalledWith({
      id: 'source',
      name: 'Plans copy',
    });
    expect(mocks.mutation).not.toHaveBeenCalled();
  });

  it('answers a failed database duplicate with no copy', async () => {
    mocks.duplicateDatabase.mockReturnValue(
      errAsync([{ code: 'NOT_FOUND', message: 'gone' }])
    );

    expect(
      await copyItem({ itemType: 'database', id: 'source', name: 'Plans' })
    ).toBeNull();
  });

  it('does not convert a forbidden GraphQL write into a REST retry or success', async () => {
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        data: {
          duplicateEntities: {
            results: [
              {
                __typename: 'GraphqlMutationError',
                errorCode: 'FORBIDDEN',
                message: 'Denied',
              },
            ],
          },
        },
      }),
    });
    expect(
      await copyItem({
        itemType: 'document',
        id: 'source',
        name: 'Original',
      })
    ).toBeNull();
    expect(mocks.edit).not.toHaveBeenCalled();
    expect(mocks.refresh).not.toHaveBeenCalled();
    expect(mocks.resources).not.toHaveBeenCalled();
  });
});
