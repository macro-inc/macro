import type { Span } from '@macro-inc/observability';
import { errAsync, okAsync, ResultAsync } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  beginSyncedDatabaseAttempt,
  createSyncedDatabase,
  discardSyncedDatabaseAttempt,
  forgetTableSyncAttempts,
  renewSyncedDatabaseAttemptSync,
  type SyncedDatabaseAttempt,
} from './database-syncs';

/** Session storage that outlives a reload of the module, as a tab's does. */
const tabStorage = new Map<string, string>();
vi.stubGlobal('sessionStorage', {
  getItem: (key: string) => tabStorage.get(key) ?? null,
  setItem: (key: string, value: string) => tabStorage.set(key, value),
  removeItem: (key: string) => tabStorage.delete(key),
  key: (index: number) => [...tabStorage.keys()][index] ?? null,
  get length() {
    return tabStorage.size;
  },
});

/** What the stand-in services saw and will answer, in order. */
const world = vi.hoisted(() => ({
  databaseCreates: [] as { id: string | undefined; parent: unknown }[],
  syncCreates: [] as { databaseId: string; id: string; parent: unknown }[],
  /** Answers for the next database creates; then success. */
  databaseAnswers: [] as ('ok' | 'lost' | 'refused' | 'pending')[],
  /** Answers for the next sync creates; then success. */
  syncAnswers: [] as ('ok' | 'failed' | { retryAfterSeconds?: number })[],
  databases: new Set<string>(),
}));

vi.mock('@app/lib/analytics', () => ({ analytics: { track: vi.fn() } }));
vi.mock('@queries/client', () => ({
  queryClient: { invalidateQueries: vi.fn() },
}));
vi.mock('@service-storage/databases', () => ({
  databasesClient: {
    create: (request: { id?: string }, trace?: { parentSpan?: unknown }) => {
      world.databaseCreates.push({ id: request.id, parent: trace?.parentSpan });
      // The server keeps the id: a replay answers the database it made.
      if (request.id) world.databases.add(request.id);
      const answer = world.databaseAnswers.shift() ?? 'ok';
      if (answer === 'pending') {
        // The tab reloads before this response arrives.
        return new ResultAsync<never, never>(new Promise(() => {}));
      }
      if (answer === 'refused') {
        // The server refuses a replay of a database since trashed or filed.
        return errAsync([{ code: 'FORBIDDEN', message: 'Forbidden' }]);
      }
      return answer === 'lost'
        ? errAsync([{ code: 'NETWORK_ERROR', message: 'response lost' }])
        : okAsync({ id: request.id });
    },
  },
}));
vi.mock('@service-cognition/database-syncs', async (original) => ({
  ...(await original<object>()),
  databaseSyncsClient: {
    create: (
      databaseId: string,
      request: { id: string },
      trace?: { parentSpan?: unknown }
    ) => {
      world.syncCreates.push({
        databaseId,
        id: request.id,
        parent: trace?.parentSpan,
      });
      const answer = world.syncAnswers.shift() ?? 'ok';
      if (answer === 'ok') {
        return okAsync({ id: request.id, databaseId, tableId: 'synced' });
      }
      if (answer === 'failed') {
        return errAsync([{ code: 'SERVER_ERROR', message: 'failed' }]);
      }
      return errAsync([
        {
          code: 'RATE_LIMITED',
          message: 'busy',
          retryAfterSeconds: answer.retryAfterSeconds,
        },
      ]);
    },
  },
}));

/** A parent span recording the children it starts. */
function parentSpan() {
  const children: { name: string; span: Span }[] = [];
  const child = (): Span =>
    ({
      setAttr: vi.fn(),
      error: vi.fn(),
      run: (operation: () => unknown) => operation(),
    }) as unknown as Span;
  const parent = {
    span: (name: string, operation: (span: Span) => Promise<unknown>) => {
      const span = child();
      children.push({ name, span });
      return operation(span);
    },
  } as unknown as Span;
  return { parent, children };
}

const source = { kind: 'granola_meetings' } as const;

beforeEach(() => {
  world.databaseCreates = [];
  world.syncCreates = [];
  world.databaseAnswers = [];
  world.syncAnswers = [];
  world.databases = new Set();
  tabStorage.clear();
});

describe('createSyncedDatabase', () => {
  it('finishes the same database and sync when a retry follows a lost response', async () => {
    const attempt: SyncedDatabaseAttempt = {
      databaseId: 'database-1',
      syncId: 'sync-1',
    };
    world.databaseAnswers = ['lost'];
    const { parent } = parentSpan();

    const first = await createSyncedDatabase(
      attempt,
      source,
      'Granola meetings',
      'test',
      parent
    );
    const retried = await createSyncedDatabase(
      attempt,
      source,
      'Granola meetings',
      'test',
      parent
    );

    expect(first.isErr() && first.error.step).toBe('database');
    expect(retried.isOk()).toBe(true);
    expect(world.databaseCreates.map(({ id }) => id)).toEqual([
      'database-1',
      'database-1',
    ]);
    expect([...world.databases]).toEqual(['database-1']);
    expect(world.syncCreates.map(({ id }) => id)).toEqual(['sync-1']);
  });

  it('keeps the database when its sync cannot be added, and the retry adds it there', async () => {
    const attempt: SyncedDatabaseAttempt = {
      databaseId: 'database-1',
      syncId: 'sync-1',
    };
    world.syncAnswers = ['failed'];
    const { parent } = parentSpan();

    const first = await createSyncedDatabase(
      attempt,
      source,
      'Granola meetings',
      'test',
      parent
    );
    expect(first.isErr() && first.error).toEqual({
      step: 'sync',
      rateLimited: false,
      retryAfterSeconds: undefined,
      conflict: false,
      idTaken: false,
      stale: false,
    });
    expect(attempt.databaseMade).toBe(true);

    const retried = await createSyncedDatabase(
      attempt,
      source,
      'Granola meetings',
      'test',
      parent
    );
    expect(retried.isOk()).toBe(true);
    expect(world.syncCreates).toEqual([
      expect.objectContaining({ databaseId: 'database-1', id: 'sync-1' }),
      expect.objectContaining({ databaseId: 'database-1', id: 'sync-1' }),
    ]);
    expect([...world.databases]).toEqual(['database-1']);
  });

  it('says how long a rate-limited source asked to wait', async () => {
    const attempt: SyncedDatabaseAttempt = {
      databaseId: 'database-1',
      syncId: 'sync-1',
    };
    world.syncAnswers = [{ retryAfterSeconds: 20 }];
    const { parent } = parentSpan();

    const created = await createSyncedDatabase(
      attempt,
      source,
      'Granola meetings',
      'test',
      parent
    );

    expect(created.isErr() && created.error).toEqual({
      step: 'sync',
      rateLimited: true,
      retryAfterSeconds: 20,
      conflict: false,
      idTaken: false,
      stale: false,
    });
  });

  it('runs each request in a child of the caller span, carried into its fetch', async () => {
    const attempt: SyncedDatabaseAttempt = {
      databaseId: 'database-1',
      syncId: 'sync-1',
    };
    const { parent, children } = parentSpan();

    await createSyncedDatabase(
      attempt,
      source,
      'Granola meetings',
      'test',
      parent
    );

    expect(children.map(({ name }) => name)).toEqual([
      'database.sync.create_database.database',
      'database.sync.create_database.sync',
    ]);
    expect(world.databaseCreates[0]?.parent).toBe(children[0]?.span);
    expect(world.syncCreates[0]?.parent).toBe(children[1]?.span);
  });

  it('reuses the ids after a reload while the first create was still in flight', async () => {
    const { parent } = parentSpan();
    world.databaseAnswers = ['pending'];
    const first = beginSyncedDatabaseAttempt('user-1', 'granola');
    void createSyncedDatabase(
      first,
      source,
      'Granola meetings',
      'test',
      parent
    );

    vi.resetModules();
    const reloaded = await import('./database-syncs');
    const resumed = reloaded.beginSyncedDatabaseAttempt('user-1', 'granola');
    const created = await reloaded.createSyncedDatabase(
      resumed,
      source,
      'Granola meetings',
      'test',
      parent
    );

    expect(created.isOk()).toBe(true);
    expect(resumed).toMatchObject({
      databaseId: first.databaseId,
      syncId: first.syncId,
    });
    expect(new Set(world.databaseCreates.map(({ id }) => id)).size).toBe(1);
  });

  it('keeps attempts apart per signed-in user', () => {
    const mine = beginSyncedDatabaseAttempt('user-1', 'granola');
    const theirs = beginSyncedDatabaseAttempt('user-2', 'granola');

    expect(theirs.databaseId).not.toBe(mine.databaseId);
  });

  it('reports a refused replay as stale, and a fresh attempt then proceeds', async () => {
    const { parent } = parentSpan();
    const stale = beginSyncedDatabaseAttempt('user-1', 'granola');
    world.databaseAnswers = ['refused'];

    const refused = await createSyncedDatabase(
      stale,
      source,
      'Granola meetings',
      'test',
      parent
    );
    expect(refused.isErr() && refused.error.stale).toBe(true);

    discardSyncedDatabaseAttempt('user-1', 'granola', stale);
    const fresh = beginSyncedDatabaseAttempt('user-1', 'granola');
    const created = await createSyncedDatabase(
      fresh,
      source,
      'Granola meetings',
      'test',
      parent
    );

    expect(fresh.databaseId).not.toBe(stale.databaseId);
    expect(created.isOk()).toBe(true);
    expect(world.syncCreates.map(({ databaseId }) => databaseId)).toEqual([
      fresh.databaseId,
    ]);
  });

  it('keeps a create attempt when its sync is seen, and renews only the saved one', () => {
    const attempt = beginSyncedDatabaseAttempt('user-1', 'granola');
    const takenSync = attempt.syncId;

    expect(renewSyncedDatabaseAttemptSync('user-1', 'granola', attempt)).toBe(
      true
    );
    expect(attempt.syncId).not.toBe(takenSync);
    expect(beginSyncedDatabaseAttempt('user-1', 'granola')).toMatchObject({
      databaseId: attempt.databaseId,
      syncId: attempt.syncId,
    });

    // Seeing or stopping its sync never ends a create-new attempt.
    forgetTableSyncAttempts(attempt.syncId);
    expect(beginSyncedDatabaseAttempt('user-1', 'granola').databaseId).toBe(
      attempt.databaseId
    );
    discardSyncedDatabaseAttempt('user-1', 'granola', attempt);
    expect(renewSyncedDatabaseAttemptSync('user-1', 'granola', attempt)).toBe(
      false
    );
  });
});
