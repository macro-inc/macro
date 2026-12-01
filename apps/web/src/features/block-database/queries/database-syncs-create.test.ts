import type { Span } from '@macro-inc/observability';
import { errAsync, okAsync } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createSyncedDatabase,
  type SyncedDatabaseAttempt,
} from './database-syncs';

/** What the stand-in services saw and will answer, in order. */
const world = vi.hoisted(() => ({
  databaseCreates: [] as { id: string | undefined; parent: unknown }[],
  syncCreates: [] as { databaseId: string; id: string; parent: unknown }[],
  /** Answers for the next database creates; then success. */
  databaseAnswers: [] as ('ok' | 'lost')[],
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
});
