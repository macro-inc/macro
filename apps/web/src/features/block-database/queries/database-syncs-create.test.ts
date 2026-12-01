import { errAsync, okAsync } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createSyncedDatabase,
  type SyncedDatabaseAttempt,
} from './database-syncs';

const calls = vi.hoisted(() => ({
  created: [] as string[],
  trashed: [] as string[],
  /** What each read of the database answers, in turn; the last repeats. */
  details: [] as { tables: { table: { id: string; version: number } }[] }[],
  syncFails: true,
}));

vi.mock('@app/lib/analytics', () => ({ analytics: { track: vi.fn() } }));
vi.mock('@queries/client', () => ({
  queryClient: { invalidateQueries: vi.fn() },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getEntityGraphqlClient: () => ({}),
}));
vi.mock('./trash-database', () => ({
  trashDatabase: (_client: unknown, id: string) => {
    calls.trashed.push(id);
    return okAsync(undefined);
  },
}));
vi.mock('@service-storage/databases', () => ({
  databasesClient: {
    create: () => {
      const id = `database-${calls.created.length + 1}`;
      calls.created.push(id);
      return okAsync({ id });
    },
    get: () =>
      okAsync(
        calls.details.length > 1 ? calls.details.shift() : calls.details[0]
      ),
    applyOps: () => okAsync({ results: [] }),
  },
}));
vi.mock('@service-cognition/database-syncs', () => ({
  databaseSyncsClient: {
    create: (databaseId: string) =>
      calls.syncFails
        ? errAsync([{ code: 'UNKNOWN', message: 'failed' }])
        : okAsync({ id: 'sync-1', databaseId, tableId: 'synced' }),
  },
}));

const source = { kind: 'granola_meetings' } as const;

beforeEach(() => {
  calls.created = [];
  calls.trashed = [];
  calls.details = [{ tables: [{ table: { id: 'first', version: 3 } }] }];
  calls.syncFails = true;
});

describe('createSyncedDatabase', () => {
  it('trashes the database it made when the sync cannot be added and nothing touched it', async () => {
    const attempt: SyncedDatabaseAttempt = { syncId: 'sync-1' };

    const created = await createSyncedDatabase(
      attempt,
      source,
      'Granola meetings',
      'test'
    );

    expect(created.isErr()).toBe(true);
    expect(calls.trashed).toEqual(['database-1']);
    expect(attempt.made).toBeUndefined();
  });

  it('keeps a database someone touched, and the retry adds the sync to it', async () => {
    const attempt: SyncedDatabaseAttempt = { syncId: 'sync-1' };
    // Read as made; a row lands in the first table before the failure.
    calls.details = [
      { tables: [{ table: { id: 'first', version: 3 } }] },
      { tables: [{ table: { id: 'first', version: 4 } }] },
    ];
    const created = await createSyncedDatabase(
      attempt,
      source,
      'Granola meetings',
      'test'
    );
    expect(created.isErr()).toBe(true);

    expect(calls.trashed).toEqual([]);
    expect(attempt.made?.databaseId).toBe('database-1');

    calls.syncFails = false;
    const retried = await createSyncedDatabase(
      attempt,
      source,
      'Granola meetings',
      'test'
    );
    expect(retried.isOk()).toBe(true);
    expect(calls.created).toEqual(['database-1']);
  });
});
