import type { EntityData } from '@entity';
import {
  onlineManager,
  QueryClient,
  QueryClientProvider,
} from '@tanstack/solid-query';
import { err, errAsync, ok, okAsync } from 'neverthrow';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { TaskEntity } from '../types/entity';

const mocks = vi.hoisted(() => ({
  deleteItem: vi.fn(),
  deleteAgentSession: vi.fn(),
  deleteCallGraphql: vi.fn(),
  deleteReminder: vi.fn(),
  deleteSchedule: vi.fn(),
  trashDatabase: vi.fn(),
  graphqlClient: { mutation: vi.fn() },
  moveEntities: vi.fn(),
  duplicateEntities: vi.fn(),
  duplicateDatabase: vi.fn(),
  accountSession: 0,
  refetchResources: vi.fn(),
  cacheHost: vi.fn(),
  moveToFolder: vi.fn(),
  copyItem: vi.fn(),
  removeSearch: vi.fn(),
  rollbackSearch: vi.fn(),
  refresh: vi.fn(),
  refreshDirectory: vi.fn(),
  failure: vi.fn(),
}));
vi.mock('@block-database/queries/trash-database', () => ({
  trashDatabase: mocks.trashDatabase,
}));
vi.mock('@core/component/FileList/itemOperations', () => ({
  deleteItem: mocks.deleteItem,
  copyItem: mocks.copyItem,
  canDuplicateItemType: (type: string) =>
    ['document', 'project', 'database'].includes(type),
  moveToFolder: mocks.moveToFolder,
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: mocks.failure },
}));
vi.mock('@queries/client', () => ({
  get queryClient() {
    return client;
  },
}));
vi.mock('@queries/auth/account-scope', async (original) => ({
  ...(await original<object>()),
  queryAccountSession: () => mocks.accountSession,
}));
vi.mock('@queries/channel/directory', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  refreshChannelDirectory: mocks.refreshDirectory,
}));
vi.mock('@queries/agent-session/entity-mutations', () => ({
  deleteAgentSession: mocks.deleteAgentSession,
}));
vi.mock('@queries/soup/cache', () => ({
  removeSearchEntities: mocks.removeSearch,
  invalidateSoupQueriesReferencing: vi.fn(),
}));
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: mocks.refresh,
}));
vi.mock('@queries/storage/entity-mutations', () => ({
  permanentlyDeleteEntity: mocks.deleteCallGraphql,
  moveEntities: mocks.moveEntities,
  duplicateEntities: mocks.duplicateEntities,
}));
vi.mock('@queries/storage/databases', () => ({
  duplicateDatabase: mocks.duplicateDatabase,
}));
vi.mock('@service-storage/util/refetchResources', () => ({
  refetchResources: mocks.refetchResources,
}));
vi.mock('@service-scheduled-action/client', () => ({
  scheduledActionClient: { deleteSchedule: mocks.deleteSchedule },
}));
vi.mock('@service-storage/client', () => ({
  storageServiceClient: {
    reminders: { deleteReminder: mocks.deleteReminder },
  },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getEntityGraphqlClient: () => mocks.graphqlClient,
  getGraphqlCacheHost: mocks.cacheHost,
}));

import { scheduledActionKeys } from '@app/features/routines/queries/keys';
import { authKeys } from '@queries/auth/keys';
import { callKeys } from '@queries/call/keys';
import { channelKeys } from '@queries/channel/keys';
import {
  GRAPHQL_SOUP_DELETE_MUTATION_KEY,
  GRAPHQL_SOUP_DELETE_RETENTION_MS,
  type GraphqlSoupDeleteContext,
  prepareGraphqlSoupRestore,
  soupOperationTime,
  usePendingGraphqlSoupDeleteKeys,
} from '@queries/soup/graphql/optimistic-deletions';
import { databasesKeys, formsKeys } from '@queries/storage/keys';
import { BulkDeleteFailure } from './bulk-delete-result';
import {
  createBulkCopyDssEntityMutation,
  createBulkDeleteDssItemsMutation,
  createBulkMoveToProjectDssEntityMutation,
  createBulkRemoveFromProjectDssEntityMutation,
  createMoveToProjectDssEntityMutation,
} from './dss';

let client: QueryClient;
let dispose: (() => void) | undefined;
const success = { __typename: 'GraphqlMutationSuccess', effects: [] };
const forbidden = {
  __typename: 'GraphqlMutationError',
  errorCode: 'FORBIDDEN',
};
const entity = (id: string, type: EntityData['type'] = 'document') =>
  ({ id, type }) as EntityData;
type MoveOutcome = typeof success | typeof forbidden;
const sent = (results: MoveOutcome[], queued = false) => ({ results, queued });
type Sent = ReturnType<typeof sent>;

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function mount() {
  let result!: {
    mutation: ReturnType<typeof createBulkDeleteDssItemsMutation>;
    pendingKeys: ReturnType<typeof usePendingGraphqlSoupDeleteKeys>;
  };
  dispose = render(
    () => (
      <QueryClientProvider client={client}>
        {(() => {
          result = {
            mutation: createBulkDeleteDssItemsMutation(),
            pendingKeys: usePendingGraphqlSoupDeleteKeys(),
          };
          return null;
        })()}
      </QueryClientProvider>
    ),
    document.body
  );
  return result;
}

beforeEach(() => {
  vi.resetAllMocks();
  mocks.accountSession = 0;
  mocks.removeSearch.mockReturnValue({ rollback: mocks.rollbackSearch });
  mocks.refresh.mockResolvedValue(undefined);
  mocks.refreshDirectory.mockResolvedValue(undefined);
  mocks.deleteItem.mockResolvedValue(true);
  mocks.trashDatabase.mockReturnValue(okAsync(undefined));
  mocks.moveToFolder.mockResolvedValue(true);
  mocks.copyItem.mockResolvedValue('copied-task');
  mocks.duplicateDatabase.mockReturnValue(okAsync('copied-database'));
  mocks.moveEntities.mockImplementation((inputs: unknown[]) =>
    Promise.resolve(sent(inputs.map(() => success)))
  );
  mocks.duplicateEntities.mockImplementation((inputs: unknown[]) =>
    Promise.resolve({
      copies: inputs.map(() => ({ ...success, copyId: 'copied-task' })),
      listsReadAgain: true,
    })
  );
  onlineManager.setOnline(true);
  client = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
});
afterEach(() => {
  for (const mutation of client.getMutationCache().getAll()) {
    (
      mutation.state.context as GraphqlSoupDeleteContext | undefined
    )?.graphqlDeletion?.release();
  }
  dispose?.();
  client.clear();
  vi.useRealTimers();
  document.body.replaceChildren();
  vi.restoreAllMocks();
});

function cacheRows(
  remove: typeof mocks.removeSearch,
  rollback: typeof mocks.rollbackSearch,
  initial: string[]
) {
  let rows = new Set(initial);
  remove.mockImplementation((ids: Set<string>) => {
    const previous = new Set(rows);
    rows = new Set([...rows].filter((id) => !ids.has(id)));
    return {
      rollback: () => {
        rollback();
        rows = new Set(previous);
      },
    };
  });
  return () => [...rows].sort();
}

function mountMutation<T>(factory: () => T): T {
  let mutation!: T;
  function Probe() {
    mutation = factory();
    return null;
  }
  dispose = render(
    () => (
      <QueryClientProvider client={client}>
        <Probe />
      </QueryClientProvider>
    ),
    document.body
  );
  return mutation;
}

const folderTask: TaskEntity = {
  id: 'task',
  type: 'document',
  name: 'Task',
  ownerId: 'viewer',
  fileType: 'md',
  subType: { type: 'task' },
  projectId: 'source',
};

describe('GraphQL Soup membership after list actions', () => {
  it('lets GraphQL mutation effects maintain Soup after a single move', async () => {
    const mutation = mountMutation(createMoveToProjectDssEntityMutation);
    await mutation.mutateAsync({
      entity: folderTask,
      project: { id: 'destination' },
    });
    expect(mocks.moveEntities.mock.calls[0]?.[0]).toEqual([
      { entity: { type: 'DOCUMENT', id: 'task' }, projectId: 'destination' },
    ]);
    expect(mocks.refresh).not.toHaveBeenCalled();
  });

  it('reports a move the durable queue still holds as queued', async () => {
    mocks.moveEntities
      .mockResolvedValueOnce(sent([success]))
      .mockResolvedValueOnce(sent([success], true));
    const mutation = mountMutation(createBulkMoveToProjectDssEntityMutation);
    const project = { id: 'destination', name: 'Destination' };
    await expect(
      mutation.mutateAsync({ entities: [folderTask], project })
    ).resolves.toEqual({ success: true, queued: false });
    await expect(
      mutation.mutateAsync({
        entities: [folderTask, { ...entity('folder', 'project'), name: 'F' }],
        project,
      })
    ).resolves.toEqual({ success: true, queued: true });
  });

  it('moves multiple items in one request without a Soup refresh', async () => {
    const mutation = mountMutation(createBulkMoveToProjectDssEntityMutation);
    await mutation.mutateAsync({
      entities: [folderTask, { ...folderTask, id: 'another-task' }],
      project: { id: 'destination', name: 'Destination' },
    });
    expect(mocks.moveEntities.mock.calls[0]?.[0]).toEqual([
      { entity: { type: 'DOCUMENT', id: 'task' }, projectId: 'destination' },
      {
        entity: { type: 'DOCUMENT', id: 'another-task' },
        projectId: 'destination',
      },
    ]);
    expect(mocks.refresh).not.toHaveBeenCalled();
  });

  it('moves items to the root while offline when the cache can queue them', async () => {
    mocks.cacheHost.mockReturnValue({ disabled: false });
    onlineManager.setOnline(false);
    const mutation = mountMutation(
      createBulkRemoveFromProjectDssEntityMutation
    );
    await mutation.mutateAsync({
      entities: [folderTask],
    });
    expect(mocks.moveEntities.mock.calls[0]?.[0]).toEqual([
      { entity: { type: 'DOCUMENT', id: 'task' }, projectId: null },
    ]);
    expect(mocks.refresh).not.toHaveBeenCalled();
  });

  it('waits to send every row in a mixed move until reconnect', async () => {
    mocks.cacheHost.mockReturnValue({ disabled: false });
    onlineManager.setOnline(false);
    const mutation = mountMutation(createBulkMoveToProjectDssEntityMutation);
    const paused = Promise.withResolvers<void>();
    const unsubscribe = client.getMutationCache().subscribe((event) => {
      if (event.type === 'updated' && event.mutation.state.isPaused)
        paused.resolve();
    });
    const result = mutation.mutateAsync({
      entities: [
        folderTask,
        { ...entity('database', 'database'), name: 'Plan' },
      ],
      project: { id: 'destination', name: 'Destination' },
    });
    try {
      await paused.promise;
      expect(mocks.moveEntities).not.toHaveBeenCalled();
      onlineManager.setOnline(true);
      await result;
      expect(mocks.moveEntities.mock.calls[0]?.[0]).toEqual([
        { entity: { type: 'DOCUMENT', id: 'task' }, projectId: 'destination' },
      ]);
      expect(mocks.moveEntities.mock.calls[1]?.[0]).toEqual([
        {
          entity: { type: 'DATABASE', id: 'database' },
          projectId: 'destination',
        },
      ]);
    } finally {
      unsubscribe();
      onlineManager.setOnline(true);
    }
  });

  it('duplicates items with server-assigned ids without a Soup refresh', async () => {
    const mutation = mountMutation(createBulkCopyDssEntityMutation);
    await mutation.mutateAsync({
      entities: [folderTask, { ...folderTask, id: 'other', name: 'Other' }],
      name: (name) => name,
    });
    expect(mocks.duplicateEntities).toHaveBeenCalledExactlyOnceWith([
      { entity: { type: 'DOCUMENT', id: 'task' }, displayName: 'Task copy' },
      { entity: { type: 'DOCUMENT', id: 'other' }, displayName: 'Other copy' },
    ]);
    expect(mocks.refresh).not.toHaveBeenCalled();
  });

  it('keeps a mixed selection online-only after losing connectivity between chunks', async () => {
    mocks.cacheHost.mockReturnValue({ disabled: false });
    const first = deferred<Sent>();
    mocks.moveEntities.mockReturnValueOnce(first.promise);
    const mutation = mountMutation(createBulkMoveToProjectDssEntityMutation);
    const result = mutation.mutateAsync({
      entities: [
        folderTask,
        { ...entity('database', 'database'), name: 'Plan' },
      ],
      project: { id: 'destination', name: 'Destination' },
    });
    await vi.waitFor(() => expect(mocks.moveEntities).toHaveBeenCalledOnce());
    expect(mocks.moveEntities.mock.calls[0]?.[2]).toBe(false);
    const paused = deferred<void>();
    const unsubscribe = client.getMutationCache().subscribe((event) => {
      if (event.type === 'updated' && event.mutation.state.isPaused)
        paused.resolve();
    });
    try {
      onlineManager.setOnline(false);
      first.resolve(sent([success]));
      await paused.promise;
      expect(mocks.moveEntities).toHaveBeenCalledOnce();
      onlineManager.setOnline(true);
      await result;
      expect(mocks.moveEntities.mock.calls.map((call) => call[2])).toEqual([
        false,
        false,
      ]);
    } finally {
      unsubscribe();
      onlineManager.setOnline(true);
    }
  });

  it.each([true, false])(
    'copies folders without requesting the catalog (%s)',
    async (listsReadAgain) => {
      mocks.duplicateEntities.mockResolvedValue({
        copies: [{ ...success, copyId: 'copied-folder' }],
        listsReadAgain,
      });
      const mutation = mountMutation(createBulkCopyDssEntityMutation);
      await mutation.mutateAsync({
        entities: [{ ...entity('folder', 'project'), name: 'Folder' }],
        name: 'Folder',
      });
      expect(mocks.refetchResources).toHaveBeenCalledExactlyOnceWith({
        refreshFolders: false,
      });
    }
  );

  it('keeps database copies on their existing database route', async () => {
    const mutation = mountMutation(createBulkCopyDssEntityMutation);
    await mutation.mutateAsync({
      entities: [{ ...entity('database', 'database'), name: 'Plan' }],
      name: 'Plan',
    });
    expect(mocks.duplicateDatabase).toHaveBeenCalledExactlyOnceWith({
      id: 'database',
      name: 'Plan copy',
    });
    expect(mocks.duplicateEntities).not.toHaveBeenCalled();
  });

  it('pauses a copy while offline and submits it once after reconnecting', async () => {
    onlineManager.setOnline(false);
    const mutation = mountMutation(createBulkCopyDssEntityMutation);
    const paused = Promise.withResolvers<void>();
    const unsubscribe = client.getMutationCache().subscribe((event) => {
      if (event.type === 'updated' && event.mutation.state.isPaused)
        paused.resolve();
    });
    const result = mutation.mutateAsync({
      entities: [folderTask],
      name: 'Plan',
    });
    try {
      await paused.promise;
      expect(mocks.duplicateEntities).not.toHaveBeenCalled();
      onlineManager.setOnline(true);
      await result;
      expect(mocks.duplicateEntities).toHaveBeenCalledExactlyOnceWith([
        { entity: { type: 'DOCUMENT', id: 'task' }, displayName: 'Plan copy' },
      ]);
    } finally {
      unsubscribe();
      onlineManager.setOnline(true);
    }
  });

  it('still moves later chunks after a partial refusal', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.moveEntities.mockResolvedValueOnce(
      sent([forbidden, ...Array.from({ length: 99 }, () => success)])
    );
    const mutation = mountMutation(createBulkMoveToProjectDssEntityMutation);
    await expect(
      mutation.mutateAsync({
        entities: Array.from({ length: 101 }, (_, i) => ({
          ...folderTask,
          id: `task-${i}`,
        })),
        project: { id: 'destination', name: 'Destination' },
      })
    ).rejects.toThrow('One or more DSS items failed to move');
    expect(
      mocks.moveEntities.mock.calls.map(([inputs]) => inputs.length)
    ).toEqual([100, 1]);
    expect(mocks.failure).toHaveBeenCalledOnce();
  });

  it('finishes older chunks before dispatching a later move', async () => {
    const held = deferred<Sent>();
    mocks.moveEntities.mockReturnValueOnce(held.promise);
    const older = mountMutation(createBulkMoveToProjectDssEntityMutation);
    const newer = mountMutation(createMoveToProjectDssEntityMutation);
    const last = { ...folderTask, id: 'row-100' };
    const first = older.mutateAsync({
      entities: Array.from({ length: 101 }, (_, index) => ({
        ...folderTask,
        id: `row-${index}`,
      })),
      project: { id: 'first', name: 'First' },
    });
    await vi.waitFor(() => expect(mocks.moveEntities).toHaveBeenCalledOnce());
    const second = newer.mutateAsync({
      entity: last,
      project: { id: 'second' },
    });
    held.resolve(sent(Array.from({ length: 100 }, () => success)));
    await Promise.all([first, second]);
    expect(
      mocks.moveEntities.mock.calls.slice(1).map(([inputs]) => inputs)
    ).toEqual([
      [{ entity: { type: 'DOCUMENT', id: last.id }, projectId: 'first' }],
      [{ entity: { type: 'DOCUMENT', id: last.id }, projectId: 'second' }],
    ]);
  });

  it('does not send a paused copy after the account changes', async () => {
    onlineManager.setOnline(false);
    const mutation = mountMutation(createBulkCopyDssEntityMutation);
    const result = mutation.mutateAsync({
      entities: [folderTask],
      name: 'Plan',
    });
    const rejected = expect(result).rejects.toThrow('Query account changed');
    await vi.waitFor(() => expect(mutation.isPaused).toBe(true));
    mocks.accountSession += 1;
    onlineManager.setOnline(true);
    await rejected;
    expect(mocks.duplicateEntities).not.toHaveBeenCalled();
  });
});

describe('bulk delete GraphQL optimism', () => {
  it.each(['throw', 'false'] as const)(
    'restores only failed rows in search after a partial %s failure',
    async (failure) => {
      vi.spyOn(console, 'error').mockImplementation(() => {});
      const search = cacheRows(mocks.removeSearch, mocks.rollbackSearch, [
        'failed',
        'deleted',
        'other',
      ]);
      const failed = entity('failed');
      const deleted = entity('deleted');
      if (failure === 'throw')
        mocks.deleteItem.mockRejectedValueOnce(new Error('failed delete'));
      else mocks.deleteItem.mockResolvedValueOnce(false);
      mocks.deleteItem.mockResolvedValueOnce(true);
      const refreshed = deferred<void>();
      mocks.refresh.mockReturnValue(refreshed.promise);
      const { mutation, pendingKeys } = mount();
      try {
        await expect(
          mutation.mutateAsync([failed, deleted])
        ).rejects.toMatchObject({
          results: [false, true],
          deletedEntities: [deleted],
          failedEntities: [failed],
        });
        expect(search()).toEqual(['failed', 'other']);
        expect([...pendingKeys()]).toEqual(['GraphqlSoupDocument:deleted']);
        expect(mocks.failure).toHaveBeenCalledWith(
          'Deleted 1 of 2 items; 1 failed'
        );
        expect(mocks.removeSearch).toHaveBeenLastCalledWith(
          new Set(['deleted']),
          expect.any(Function)
        );
      } finally {
        refreshed.resolve();
      }
    }
  );

  it('reconciles successful call/routine deletes despite sibling failures', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const invalidate = vi
      .spyOn(client, 'invalidateQueries')
      .mockResolvedValue(undefined);
    const schedules = [
      { id: 'deleted-auto' },
      { id: 'failed-auto' },
      { id: 'other-auto' },
    ];
    client.setQueryData(scheduledActionKeys.list.queryKey, schedules);
    mocks.deleteItem.mockRejectedValue(new Error('document delete failed'));
    mocks.deleteCallGraphql.mockResolvedValue(undefined);
    mocks.deleteSchedule.mockImplementation(
      async ({ scheduleId }: { scheduleId: string }) =>
        scheduleId === 'deleted-auto'
          ? ok(undefined)
          : err([{ code: 'FORBIDDEN', message: 'schedule delete failed' }])
    );
    const { mutation } = mount();
    await expect(
      mutation.mutateAsync([
        entity('failed-document'),
        entity('deleted-call', 'call'),
        entity('deleted-auto', 'routine'),
        entity('failed-auto', 'routine'),
      ])
    ).rejects.toBeInstanceOf(BulkDeleteFailure);
    expect(mocks.deleteCallGraphql).toHaveBeenCalledWith(
      { type: 'CALL', id: 'deleted-call' },
      {
        onDispatched: expect.any(Function),
        onAcknowledged: expect.any(Function),
      }
    );
    expect(invalidate).toHaveBeenCalledWith({ queryKey: callKeys._def });
    expect(invalidate).toHaveBeenCalledWith({
      queryKey: scheduledActionKeys.list.queryKey,
    });
    expect(client.getQueryData(scheduledActionKeys.list.queryKey)).toEqual([
      schedules[1],
      schedules[2],
    ]);
    expect(mocks.failure).toHaveBeenCalledWith(
      'Deleted 2 of 4 items; 2 failed'
    );
  });

  it('drops a deleted sub-routine, and those of a deleted routine, from the list', async () => {
    const invalidate = vi
      .spyOn(client, 'invalidateQueries')
      .mockResolvedValue(undefined);
    const subRoutines = [
      { id: 'deleted-child', sub_routine: { parent_id: 'kept-parent' } },
      { id: 'orphaned-child', sub_routine: { parent_id: 'deleted-parent' } },
      { id: 'other-child', sub_routine: { parent_id: 'kept-parent' } },
    ];
    client.setQueryData(scheduledActionKeys.subRoutines.queryKey, subRoutines);
    mocks.deleteSchedule.mockResolvedValue(ok(undefined));
    const { mutation } = mount();
    await mutation.mutateAsync([
      entity('deleted-child', 'routine'),
      entity('deleted-parent', 'routine'),
    ]);
    expect(
      client.getQueryData(scheduledActionKeys.subRoutines.queryKey)
    ).toEqual([subRoutines[2]]);
    expect(invalidate).toHaveBeenCalledWith({
      queryKey: scheduledActionKeys.subRoutines.queryKey,
    });
    expect(invalidate).toHaveBeenCalledWith({
      queryKey: scheduledActionKeys.children._def,
    });
  });

  it('re-reads the database and form lists after a folder is deleted', async () => {
    const invalidate = vi
      .spyOn(client, 'invalidateQueries')
      .mockResolvedValue(undefined);
    mocks.deleteItem.mockResolvedValue(true);
    const { mutation } = mount();
    await expect(
      mutation.mutateAsync([entity('folder-1', 'project')])
    ).resolves.toMatchObject({ results: [true] });
    // Its databases and forms return to the root on the server.
    expect(invalidate).toHaveBeenCalledWith({
      queryKey: databasesKeys.list.queryKey,
    });
    expect(invalidate).toHaveBeenCalledWith({
      queryKey: formsKeys.list.queryKey,
    });
  });

  it('trashes databases through the database API instead of DSS delete', async () => {
    const { mutation } = mount();
    await expect(
      mutation.mutateAsync([entity('db-1', 'database')])
    ).resolves.toMatchObject({ results: [true] });
    expect(mocks.trashDatabase).toHaveBeenCalledWith(
      mocks.graphqlClient,
      'db-1'
    );
    expect(mocks.deleteItem).not.toHaveBeenCalled();
  });

  it('restores a refused database deletion', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.trashDatabase.mockReturnValue(errAsync({ kind: 'unreachable' }));
    const { mutation } = mount();
    await expect(
      mutation.mutateAsync([entity('db-1', 'database')])
    ).rejects.toBeDefined();
    expect(mocks.rollbackSearch).toHaveBeenCalled();
    expect(mocks.failure).toHaveBeenCalled();
  });

  it('does not remove or invalidate unsuccessful side-effect entities', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const invalidate = vi
      .spyOn(client, 'invalidateQueries')
      .mockResolvedValue(undefined);
    const schedules = [{ id: 'failed-auto' }];
    client.setQueryData(scheduledActionKeys.list.queryKey, schedules);
    mocks.deleteCallGraphql.mockRejectedValue(new Error('failed call'));
    mocks.deleteSchedule.mockRejectedValue(new Error('failed schedule'));
    const { mutation } = mount();
    await expect(
      mutation.mutateAsync([
        entity('failed-call', 'call'),
        entity('failed-auto', 'routine'),
      ])
    ).rejects.toThrow('failed call');
    expect(invalidate).not.toHaveBeenCalled();
    expect(client.getQueryData(scheduledActionKeys.list.queryKey)).toEqual(
      schedules
    );
  });

  it('restores a boolean-only total failure', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.deleteItem.mockResolvedValue(false);
    const { mutation } = mount();
    const result = mutation.mutateAsync([entity('failed')]);
    await expect(result).rejects.toThrow('Failed to delete items');
    expect(mocks.rollbackSearch).toHaveBeenCalledOnce();
    expect(mocks.failure).toHaveBeenCalledWith('Failed to delete items');
  });

  it('hides only deletable ids until deletion and GraphQL refresh both finish', async () => {
    const network = deferred<boolean>();
    const refreshed = deferred<void>();
    mocks.deleteItem.mockReturnValue(network.promise);
    mocks.refresh.mockReturnValue(refreshed.promise);
    const { mutation, pendingKeys } = mount();
    const result = mutation.mutateAsync([
      entity('task-1'),
      entity('task-2'),
      entity('message', 'channel_message'),
    ]);
    await vi.waitFor(() =>
      expect([...pendingKeys()]).toEqual([
        'GraphqlSoupDocument:task-1',
        'GraphqlSoupDocument:task-2',
      ])
    );
    expect(mocks.deleteItem).toHaveBeenCalledTimes(2);
    expect(mocks.refresh).not.toHaveBeenCalled();
    network.resolve(true);
    await expect(result).resolves.toMatchObject({ results: [true, true] });
    await vi.waitFor(() => expect(mutation.isPending).toBe(false));
    expect(mocks.refresh).toHaveBeenCalledWith({
      refreshed: expect.any(WeakMap),
      throwOnError: true,
      where: expect.any(Function),
    });
    const { where } = mocks.refresh.mock.calls[0][0];
    expect(where({ params: { sort_method: 'viewed_at' } })).toBe(true);
    expect(where({ params: { sort_method: 'updated_at' } })).toBe(false);
    expect([...pendingKeys()]).toEqual([
      'GraphqlSoupDocument:task-1',
      'GraphqlSoupDocument:task-2',
    ]);
    refreshed.resolve();
    await vi.waitFor(() => expect(pendingKeys().size).toBe(0));
  });

  it('restores a failed delete without a success acknowledgement', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const network = deferred<boolean>();
    mocks.deleteItem.mockReturnValue(network.promise);
    const { mutation, pendingKeys } = mount();
    const error = new Error('delete failed');
    const result = expect(
      mutation.mutateAsync([entity('task')])
    ).rejects.toThrow(error);
    await vi.waitFor(() =>
      expect(pendingKeys().has('GraphqlSoupDocument:task')).toBe(true)
    );
    network.reject(error);
    await result;
    expect(mocks.refresh).not.toHaveBeenCalled();
    expect(mocks.rollbackSearch).toHaveBeenCalledOnce();
    expect(mocks.failure).toHaveBeenCalledWith('Failed to delete items');
    expect(pendingKeys().has('GraphqlSoupDocument:task')).toBe(false);
    await vi.waitFor(() => expect(pendingKeys().size).toBe(0));
  });

  it('hands a confirmed GraphQL delete off to its write receipt without another list read', async () => {
    const receipt = deferred<boolean>();
    mocks.deleteItem.mockImplementation(async (_entity, acknowledge) => {
      acknowledge?.onAcknowledged(receipt.promise);
      return true;
    });
    const { mutation, pendingKeys } = mount();
    await mutation.mutateAsync([entity('task')]);
    expect([...pendingKeys()]).toEqual(['GraphqlSoupDocument:task']);
    receipt.resolve(true);
    expect(mocks.refresh).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(pendingKeys().size).toBe(0));
  });

  it('hides a deleted agent session until this device drops it, without another list read', async () => {
    const dropped = deferred<boolean>();
    mocks.deleteAgentSession.mockImplementation(async (_id, acknowledge) => {
      acknowledge?.onAcknowledged(dropped.promise);
    });
    const { mutation, pendingKeys } = mount();
    await mutation.mutateAsync([entity('session', 'agent_session')]);
    expect(mocks.deleteAgentSession).toHaveBeenCalledWith(
      'session',
      expect.objectContaining({ onAcknowledged: expect.any(Function) })
    );
    expect([...pendingKeys()]).toEqual(['GraphqlSoupAgentSession:session']);
    dropped.resolve(true);
    expect(mocks.refresh).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(pendingKeys().size).toBe(0));
  });

  it('orders same-tab restores against each dispatch while other bulk deletes are pending', async () => {
    const waitingForAccess = deferred<void>();
    const sibling = deferred<void>();
    mocks.deleteItem.mockImplementation(async ({ id }, acknowledge) => {
      if (id === 'waiting') await waitingForAccess.promise;
      acknowledge.onDispatched(soupOperationTime());
      if (id === 'sibling') await sibling.promise;
      acknowledge.onAcknowledged(Promise.resolve(false));
      return true;
    });
    const { mutation, pendingKeys } = mount();
    const request = mutation.mutateAsync([
      entity('restored'),
      entity('waiting'),
      entity('sibling'),
    ]);
    await vi.waitFor(() => expect(mocks.deleteItem).toHaveBeenCalledTimes(3));
    const confirmRestore = prepareGraphqlSoupRestore();
    confirmRestore([
      'GraphqlSoupDocument:restored',
      'GraphqlSoupDocument:waiting',
    ]);
    try {
      expect([...pendingKeys()]).toEqual([
        'GraphqlSoupDocument:waiting',
        'GraphqlSoupDocument:sibling',
      ]);
    } finally {
      waitingForAccess.resolve();
      sibling.resolve();
      await request;
    }
    expect([...pendingKeys()]).toEqual([
      'GraphqlSoupDocument:waiting',
      'GraphqlSoupDocument:sibling',
    ]);
  });

  it('revalidates partial boolean failures without treating every item as deleted', async () => {
    mocks.deleteItem.mockResolvedValueOnce(true).mockResolvedValueOnce(false);
    const refreshed = deferred<void>();
    mocks.refresh.mockReturnValue(refreshed.promise);
    const { mutation, pendingKeys } = mount();
    await expect(
      mutation.mutateAsync([entity('deleted'), entity('retained')])
    ).rejects.toMatchObject({
      results: [true, false],
      message: 'Deleted 1 of 2 items; 1 failed',
    });
    expect(mocks.refresh).toHaveBeenCalledOnce();
    expect([...pendingKeys()]).toEqual(['GraphqlSoupDocument:deleted']);
    refreshed.resolve();
    await vi.waitFor(() => expect(pendingKeys().size).toBe(0));
  });

  it('retains only the successful entity type when equal IDs have different outcomes', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.deleteItem.mockResolvedValueOnce(true).mockResolvedValueOnce(false);
    const refreshed = deferred<void>();
    mocks.refresh.mockReturnValue(refreshed.promise);
    const { mutation, pendingKeys } = mount();
    await expect(
      mutation.mutateAsync([
        entity('shared', 'document'),
        entity('shared', 'chat'),
      ])
    ).rejects.toBeInstanceOf(BulkDeleteFailure);
    expect([...pendingKeys()]).toEqual(['GraphqlSoupDocument:shared']);
    refreshed.resolve();
    await vi.waitFor(() => expect(pendingKeys().size).toBe(0));
  });
  it('registers a GraphQL deletion under the shared mutation key', async () => {
    const network = deferred<boolean>();
    const refreshed = deferred<void>();
    mocks.deleteItem.mockReturnValue(network.promise);
    mocks.refresh.mockReturnValue(refreshed.promise);
    const { mutation, pendingKeys } = mount();
    const result = mutation.mutateAsync([entity('task')]);
    await vi.waitFor(() => expect(mocks.deleteItem).toHaveBeenCalledOnce());
    expect(pendingKeys().has('GraphqlSoupDocument:task')).toBe(true);
    const cached = client.getMutationCache().getAll()[0];
    expect(cached.options.mutationKey).toEqual(
      GRAPHQL_SOUP_DELETE_MUTATION_KEY
    );
    expect(
      Boolean(
        (cached.state.context as GraphqlSoupDeleteContext).graphqlDeletion
      )
    ).toBe(true);
    network.resolve(true);
    await result;
    expect(mocks.refresh).toHaveBeenCalledTimes(1);
    refreshed.resolve();
    await vi.waitFor(() => expect(pendingKeys().size).toBe(0));
  });

  it('does not recreate deletion state after the client is cleared during an API request', async () => {
    const network = deferred<boolean>();
    mocks.deleteItem.mockReturnValue(network.promise);
    const { mutation } = mount();
    const result = mutation.mutateAsync([entity('task')]);
    await vi.waitFor(() => expect(mocks.deleteItem).toHaveBeenCalledOnce());
    client.clear();
    network.resolve(true);
    await result;
    expect(mocks.refresh).not.toHaveBeenCalled();
    expect(client.getQueryCache().getAll()).toEqual([]);
  });

  it('does not restore old snapshots when a partial failure arrives after client clearing', async () => {
    const network = deferred<boolean>();
    mocks.deleteItem
      .mockReturnValueOnce(network.promise)
      .mockResolvedValueOnce(true);
    const { mutation } = mount();
    const result = expect(
      mutation.mutateAsync([entity('failed'), entity('deleted')])
    ).rejects.toBeInstanceOf(BulkDeleteFailure);
    await vi.waitFor(() => expect(mocks.deleteItem).toHaveBeenCalledTimes(2));
    client.clear();
    network.resolve(false);
    await result;
    expect(mocks.rollbackSearch).not.toHaveBeenCalled();
    expect(mocks.refresh).not.toHaveBeenCalled();
    expect(client.getQueryCache().getAll()).toEqual([]);
  });

  it('retains successful deletes after a refresh error and clears them on retry success', async () => {
    vi.useFakeTimers();
    mocks.refresh
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValue(undefined);
    const { mutation, pendingKeys } = mount();
    await mutation.mutateAsync([entity('task')]);
    await vi.advanceTimersByTimeAsync(0);
    expect(mutation.isPending).toBe(false);
    expect([...pendingKeys()]).toEqual(['GraphqlSoupDocument:task']);
    await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.refresh).toHaveBeenCalledTimes(2);
    expect(pendingKeys().size).toBe(0);
    await vi.advanceTimersByTimeAsync(GRAPHQL_SOUP_DELETE_RETENTION_MS);
    expect(mocks.refresh).toHaveBeenCalledTimes(2);
  });

  it('retains the successful siblings when another delete throws, waiting for every outcome', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const slowSuccess = deferred<boolean>();
    const refreshed = deferred<void>();
    mocks.deleteItem
      .mockRejectedValueOnce(new Error('delete failed'))
      .mockReturnValueOnce(slowSuccess.promise);
    mocks.refresh.mockReturnValue(refreshed.promise);
    const { mutation, pendingKeys } = mount();
    const result = expect(
      mutation.mutateAsync([entity('failed'), entity('deleted')])
    ).rejects.toThrow('Deleted 1 of 2 items; 1 failed');
    await vi.waitFor(() => expect(mocks.deleteItem).toHaveBeenCalledTimes(2));
    expect(mocks.refresh).not.toHaveBeenCalled();
    slowSuccess.resolve(true);
    await result;
    expect([...pendingKeys()]).toEqual(['GraphqlSoupDocument:deleted']);
    refreshed.resolve();
    await vi.waitFor(() => expect(pendingKeys().size).toBe(0));
  });
});

describe('moving databases and forms between folders', () => {
  const listedDatabase = {
    database: {
      id: 'intake',
      name: 'Client intake',
      owner_id: 'viewer',
      created_at: '2026-10-01T00:00:00Z',
      trashed_at: null,
      project_id: null,
    },
    grant: 'owner',
    tables: [],
  };
  const listedForm = {
    form: { id: 'survey', name: 'Survey', projectId: 'old' },
    access: 'owner',
  };
  const filed = () => ({
    database: (
      client.getQueryData(databasesKeys.list.queryKey) as
        | (typeof listedDatabase)[]
        | undefined
    )?.[0]?.database.project_id,
    form: (
      client.getQueryData(formsKeys.list.queryKey) as
        | (typeof listedForm)[]
        | undefined
    )?.[0]?.form.projectId,
  });
  const seed = () => {
    client.setQueryData(databasesKeys.list.queryKey, [listedDatabase]);
    client.setQueryData(formsKeys.list.queryKey, [listedForm]);
  };

  it('files them in the Drive lists at once and sends both moves together', async () => {
    seed();
    const pending = deferred<Sent>();
    mocks.moveEntities.mockReturnValue(pending.promise);
    const mutation = mountMutation(createBulkMoveToProjectDssEntityMutation);
    const result = mutation.mutateAsync({
      entities: [
        { ...entity('intake', 'database'), name: 'Client intake' },
        { ...entity('survey', 'form'), name: 'Survey' },
      ],
      project: { id: 'clients', name: 'Clients' },
    });
    await vi.waitFor(() =>
      expect(filed()).toEqual({ database: 'clients', form: 'clients' })
    );
    pending.resolve(sent([success, success]));
    await result;
    expect(mocks.moveEntities.mock.calls[0]?.[0]).toEqual([
      { entity: { type: 'DATABASE', id: 'intake' }, projectId: 'clients' },
      { entity: { type: 'FORM', id: 'survey' }, projectId: 'clients' },
    ]);
    expect(
      client.getQueryState(databasesKeys.list.queryKey)?.isInvalidated
    ).toBe(true);
    expect(client.getQueryState(formsKeys.list.queryKey)?.isInvalidated).toBe(
      true
    );
  });

  it('rolls back the optimistic Drive lists and toasts on a partial refusal', async () => {
    seed();
    vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.moveEntities.mockResolvedValue(sent([success, forbidden]));
    const mutation = mountMutation(createBulkMoveToProjectDssEntityMutation);
    await expect(
      mutation.mutateAsync({
        entities: [
          { ...entity('intake', 'database'), name: 'Client intake' },
          { ...entity('survey', 'form'), name: 'Survey' },
        ],
        project: { id: 'clients', name: 'Clients' },
      })
    ).rejects.toThrow();
    expect(filed()).toEqual({ database: 'clients', form: 'old' });
    expect(mocks.failure).toHaveBeenCalledOnce();
  });

  it('leaves the new account cache alone when an old move settles', async () => {
    seed();
    const pending = deferred<Sent>();
    mocks.moveEntities.mockReturnValue(pending.promise);
    const mutation = mountMutation(createBulkMoveToProjectDssEntityMutation);
    const result = mutation.mutateAsync({
      entities: [{ ...entity('intake', 'database'), name: 'Intake' }],
      project: { id: 'clients', name: 'Clients' },
    });
    const rejected = expect(result).rejects.toThrow('Query account changed');
    await vi.waitFor(() => expect(mocks.moveEntities).toHaveBeenCalledOnce());
    mocks.accountSession += 1;
    client.setQueryData(databasesKeys.list.queryKey, [
      {
        ...listedDatabase,
        database: { ...listedDatabase.database, project_id: 'new-account' },
      },
    ]);
    pending.resolve(sent([forbidden]));
    await rejected;
    expect(filed().database).toBe('new-account');
    expect(mocks.failure).not.toHaveBeenCalled();
  });

  it('takes them out of their folder', async () => {
    seed();
    const mutation = mountMutation(
      createBulkRemoveFromProjectDssEntityMutation
    );
    await mutation.mutateAsync({
      entities: [entity('intake', 'database'), entity('survey', 'form')],
    });
    expect(filed()).toEqual({ database: null, form: null });
    expect(mocks.moveEntities.mock.calls[0]?.[0]).toEqual([
      { entity: { type: 'DATABASE', id: 'intake' }, projectId: null },
      { entity: { type: 'FORM', id: 'survey' }, projectId: null },
    ]);
  });
});

describe('channel deletion', () => {
  it('keeps confirmed channel deletions removed when a sibling fails', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const search = cacheRows(mocks.removeSearch, mocks.rollbackSearch, [
      'deleted-channel',
      'failed',
      'other',
    ]);
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    const failure = deferred<boolean>();
    mocks.deleteItem.mockReturnValue(failure.promise);
    const deleted = entity('deleted-channel', 'channel');
    const failed = entity('failed');
    const { mutation } = mount();

    const result = expect(
      mutation.mutateAsync([deleted, failed])
    ).rejects.toMatchObject({
      deletedEntities: [deleted],
      failedEntities: [failed],
      results: [true, false],
    });
    await vi.waitFor(() => expect(mocks.deleteItem).toHaveBeenCalledOnce());
    expect(search()).toEqual(['other']);
    expect(mutation.isPending).toBe(true);
    failure.reject(new Error('document delete failed'));
    await result;

    expect(search()).toEqual(['failed', 'other']);
    expect(invalidate).toHaveBeenCalledWith(
      expect.objectContaining({ queryKey: channelKeys._def })
    );
    expect(mocks.failure).toHaveBeenCalledWith(
      'Deleted 1 of 2 items; 1 failed'
    );
  });

  it('deletes channels and refreshes channel caches', async () => {
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    const { mutation } = mount();

    await expect(
      mutation.mutateAsync([entity('channel-id', 'channel')])
    ).resolves.toMatchObject({ results: [true] });

    expect(mocks.deleteCallGraphql).toHaveBeenCalledWith(
      { type: 'CHANNEL', id: 'channel-id' },
      {
        onDispatched: expect.any(Function),
        onAcknowledged: expect.any(Function),
      }
    );
    expect(invalidate).toHaveBeenCalledWith(
      expect.objectContaining({ queryKey: channelKeys._def })
    );
  });

  it('takes only the confirmed deletions out of the directory, in one refresh that rereads it', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.deleteCallGraphql.mockImplementation(async ({ id }) => {
      if (id === 'refused') throw new Error('refused');
    });
    const open = channelKeys.withID('first').queryKey;
    const attachments = channelKeys.attachments('second', 'image').queryKey;
    const refused = channelKeys.withID('refused').queryKey;
    const other = channelKeys.participants('other').queryKey;
    const directory = channelKeys.directory(
      'macro|viewer@example.com'
    ).queryKey;
    const quickAccess = channelKeys.quickAccessGraphql(
      'client',
      'macro|viewer@example.com',
      0
    ).queryKey;
    for (const key of [
      open,
      attachments,
      refused,
      other,
      directory,
      quickAccess,
    ])
      client.setQueryData(key, {});
    const { mutation } = mount();

    await expect(
      mutation.mutateAsync([
        entity('first', 'channel'),
        entity('refused', 'channel'),
        entity('second', 'channel'),
      ])
    ).rejects.toBeInstanceOf(BulkDeleteFailure);

    expect(mocks.refreshDirectory).toHaveBeenCalledOnce();
    expect(mocks.refreshDirectory).toHaveBeenCalledWith([], {
      removed: ['first', 'second'],
    });
    expect(client.getQueryState(open)?.isInvalidated).toBe(true);
    expect(client.getQueryState(attachments)?.isInvalidated).toBe(true);
    // A channel that was not deleted keeps its reads.
    expect(client.getQueryState(refused)?.isInvalidated).toBe(false);
    expect(client.getQueryState(other)?.isInvalidated).toBe(false);
    // Left to the directory's own refresh, which reads it once, and to Quick
    // Access, which rereads the cache when the deletion reaches it.
    expect(client.getQueryState(directory)?.isInvalidated).toBe(false);
    expect(client.getQueryState(quickAccess)?.isInvalidated).toBe(false);
  });

  it('refreshes the directory as the sign-in that deleted, after another signs in', async () => {
    client.setQueryData(authKeys.userInfo.queryKey, {
      id: 'macro|viewer@example.com',
      authenticated: true,
    });
    const deleting = deferred<void>();
    mocks.deleteCallGraphql.mockImplementation(() => deleting.promise);
    const { mutation } = mount();

    const deleted = mutation.mutateAsync([entity('gone', 'channel')]);
    await vi.waitFor(() => expect(mocks.deleteCallGraphql).toHaveBeenCalled());
    client.setQueryData(authKeys.userInfo.queryKey, {
      id: 'macro|other@example.com',
      authenticated: true,
    });
    // The new sign-in's read of the same channel.
    const otherRead = channelKeys.withID('gone').queryKey;
    client.setQueryData(otherRead, {});
    deleting.resolve();
    await deleted;

    expect(mocks.refreshDirectory).toHaveBeenCalledWith([], {
      removed: ['gone'],
      writer: expect.objectContaining({ userId: 'macro|viewer@example.com' }),
    });
    // The new sign-in's channel reads are its own.
    expect(client.getQueryState(otherRead)?.isInvalidated).toBe(false);
  });
});
