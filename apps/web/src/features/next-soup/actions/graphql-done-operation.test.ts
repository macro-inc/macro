import type { EmailEntity, EntityData } from '@entity';
import type { UnifiedNotification } from '@notifications';
import { authKeys } from '@queries/auth/keys';
import { createGraphqlSoupDoneProjection } from '@queries/soup/graphql/done-projection';
import { usePendingGraphqlSoupDone } from '@queries/soup/graphql/optimistic-done';
import type { SoupItemsData } from '@queries/soup/items';
import { QueryClient } from '@tanstack/solid-query';
import { CombinedError } from '@urql/core';
import { GraphQLError } from 'graphql';
import { createMemo, createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createGraphqlDoneOperation,
  doneEntityKey,
} from './graphql-done-operation';
import {
  notificationReceipt,
  reportDoneWriteOutcomes,
} from './tests/done-write-fixture';

type DoneArgs = Parameters<
  typeof import('../utils').executeMarkEntitiesDone
>[0];
const writes = vi.hoisted(() => ({
  done: vi.fn<(args: DoneArgs) => Promise<string[]>>(),
  undone: vi.fn(),
  notificationOverride: vi.fn(() =>
    Object.assign(vi.fn(), { release: vi.fn() })
  ),
  confirmDone: vi.fn((_ids: readonly string[]) => false),
}));
vi.mock('../utils', () => ({
  executeMarkEntitiesDone: writes.done,
  executeMarkEntitiesUndone: writes.undone,
}));
vi.mock('@queries/client', () => ({
  get queryClient() {
    return client;
  },
}));
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: vi.fn(async () => {}),
}));
vi.mock('@notifications', () => ({
  setDoneOverride: writes.notificationOverride,
}));
vi.mock('@queries/notification/state-cache', () => ({
  confirmEntityNotificationsDone: writes.confirmDone,
}));

let client: QueryClient;
const cleanup: (() => void)[] = [];
beforeEach(() => {
  vi.useFakeTimers();
  writes.done.mockReset();
  writes.undone.mockReset();
  writes.notificationOverride.mockClear();
  writes.confirmDone.mockReset();
  writes.confirmDone.mockReturnValue(false);
  client = new QueryClient();
  client.setQueryData(authKeys.userInfo.queryKey, {
    userId: 'viewer',
    authenticated: true,
  });
});
afterEach(() => {
  for (const dispose of cleanup.splice(0)) dispose();
  client.clear();
  vi.useRealTimers();
});

const document = (id: string) =>
  ({
    type: 'document',
    id,
    name: id,
    notifications: [
      { id: `n-${id}`, state: 'unseen', created_at: '2020-01-01T00:00:00Z' },
    ],
  }) as unknown as EntityData;

function setup(
  grouped: boolean,
  targets: string[],
  knownIds: (id: string) => string[] = (id) => [`n-${id}`]
) {
  const source: SoupItemsData = {
    entities: [document('a'), document('b')],
    groups: grouped
      ? [
          {
            key: 'group',
            label: 'Group',
            displayOrder: 0,
            itemIds: ['a', 'b'],
            totalCount: 2,
            nextCursor: null,
          },
        ]
      : undefined,
  };
  const reply = Promise.withResolvers<UnifiedNotification[]>();
  writes.done.mockImplementationOnce(async (args) => {
    const rows = await reply.promise;
    args.onWriteSettled?.({
      kind: 'entity-notifications',
      result: { status: 'fulfilled', value: rows },
    });
    return rows.map(({ id }) => id);
  });
  return createRoot((dispose) => {
    const pending = usePendingGraphqlSoupDone();
    const project = createGraphqlSoupDoneProjection();
    const deleted = new Set<string>();
    const visible = createMemo(
      () => project('same-query', source, pending(), true, deleted)!
    );
    const entities = source.entities.filter(({ id }) => targets.includes(id));
    const operation = createGraphqlDoneOperation({
      entities,
      emailIds: [],
      notificationIds: [],
      notificationIdsByEntity: new Map(
        entities.map((entity) => [doneEntityKey(entity), knownIds(entity.id)])
      ),
      notificationEntities: entities.map(({ id }) => ({
        type: 'document',
        id,
      })),
      scopeChannelThreads: false,
    });
    cleanup.push(() => {
      operation.releaseGraphql();
      dispose();
    });
    return { operation, visible, pending, source, reply };
  });
}

describe('no-op receipts with real GraphQL display intents', () => {
  it.each([false, true])(
    'releases an unacknowledged hide without waiting for stale readers (grouped=%s)',
    async (grouped) => {
      const { operation, visible, pending, source, reply } = setup(grouped, [
        'a',
      ]);
      await vi.waitFor(() =>
        expect(visible().entities.map(({ id }) => id)).toEqual(['b'])
      );
      const write = operation.execute();
      reply.resolve([]);
      await write;
      operation.settle(); // Same success path that used to pin the unacknowledged hide.
      await vi.waitFor(() => expect(pending()).toEqual([]));
      expect(operation.hasAccepted()).toBe(false);
      expect(operation.completedCount()).toBe(0);
      expect(
        writes.notificationOverride.mock.results[0].value
      ).toHaveBeenCalledOnce();
      expect(visible()).toBe(source);
      await vi.advanceTimersByTimeAsync(120_001);
      expect(visible()).toBe(source);
      expect(writes.done).toHaveBeenCalledOnce();
      expect(writes.undone).not.toHaveBeenCalled();
    }
  );

  it.each([false, true])(
    'releases only the no-op sibling while accepted intent awaits acknowledgement (grouped=%s)',
    async (grouped) => {
      const { operation, visible, pending, source, reply } = setup(grouped, [
        'a',
        'b',
      ]);
      await vi.waitFor(() => expect(visible().entities).toEqual([]));
      const write = operation.execute();
      reply.resolve([
        notificationReceipt('n-a', { type: 'document', id: 'a' }),
      ]);
      await write;
      operation.settle();
      await vi.waitFor(() =>
        expect(visible().entities.map(({ id }) => id)).toEqual(['b'])
      );
      expect(visible().entities[0]).toBe(source.entities[1]);
      expect(operation.completedCount()).toBe(1);
      expect(
        writes.notificationOverride.mock.results[0].value
      ).not.toHaveBeenCalled();
      expect(
        writes.notificationOverride.mock.results[1].value
      ).toHaveBeenCalledOnce();
      expect(pending()).toHaveLength(1);
      if (grouped)
        expect(visible().groups?.[0]).toMatchObject({
          itemIds: ['b'],
          totalCount: 1,
        });
      await vi.advanceTimersByTimeAsync(120_001);
      expect(visible().entities.map(({ id }) => id)).toEqual(['b']);
      expect(pending()).toHaveLength(1);
    }
  );
});

describe('partial receipts with the normalized cache', () => {
  it('records known rows the server left out as done, and undoes only its own', async () => {
    writes.confirmDone.mockReturnValue(true);
    const { operation, reply } = setup(false, ['a'], (id) => [
      `n-${id}`,
      `n-${id}-earlier`,
    ]);
    const write = operation.execute();
    // n-a changed; n-a-earlier was already done on the server and left out.
    reply.resolve([notificationReceipt('n-a', { type: 'document', id: 'a' })]);
    await write;
    operation.settle();

    expect(writes.confirmDone).toHaveBeenCalledExactlyOnceWith(['n-a-earlier']);
    expect(operation.completedCount()).toBe(1);
    expect(operation.hasNoopRows()).toBe(false);
    writes.undone.mockResolvedValue(undefined);
    await operation.undo();
    expect(writes.undone).toHaveBeenCalledWith(
      expect.objectContaining({ notificationIds: ['n-a'] })
    );
  });
});

describe('no-op receipts with the normalized cache', () => {
  it('records stale notifications as done and keeps the row hidden', async () => {
    writes.confirmDone.mockReturnValue(true);
    const { operation, visible, reply } = setup(false, ['a']);
    await vi.waitFor(() =>
      expect(visible().entities.map(({ id }) => id)).toEqual(['b'])
    );
    const write = operation.execute();
    // The server changed nothing: it already held the entity as done.
    reply.resolve([]);
    await write;
    operation.settle();

    expect(writes.confirmDone).toHaveBeenCalledExactlyOnceWith(['n-a']);
    expect(operation.hasNoopRows()).toBe(false);
    expect(operation.completedCount()).toBe(1);
    // No rollback: the row does not come back while its cache catches up.
    expect(
      writes.notificationOverride.mock.results[0].value
    ).not.toHaveBeenCalled();
    expect(visible().entities.map(({ id }) => id)).toEqual(['b']);
    // Nothing changed on the server, so Undo has nothing to reverse.
    await operation.undo();
    expect(writes.undone).not.toHaveBeenCalled();
  });
});

describe('offline entity notification clears', () => {
  const offline = () =>
    new CombinedError({ networkError: new TypeError('Failed to fetch') });

  it('queues the known notifications by ID when the entity write cannot reach the server', async () => {
    const { operation, visible } = setup(false, ['a']);
    writes.done.mockReset();
    writes.done.mockImplementationOnce(async (args) => {
      const error = offline();
      args.onWriteSettled?.({
        kind: 'entity-notifications',
        result: { status: 'rejected', reason: error },
      });
      throw error;
    });
    // The ID-scoped write is durably queued and replayed on reconnect.
    writes.done.mockImplementationOnce(async (args) => {
      reportDoneWriteOutcomes(args, { status: 'fulfilled', value: [] });
      return [];
    });
    await vi.waitFor(() =>
      expect(visible().entities.map(({ id }) => id)).toEqual(['b'])
    );

    await operation.execute();

    expect(writes.done).toHaveBeenCalledTimes(2);
    expect(writes.done.mock.calls[1][0]).toMatchObject({
      emailIds: [],
      notificationIds: ['n-a'],
    });
    expect(writes.done.mock.calls[1][0].notificationEntities ?? []).toEqual([]);
    expect(operation.hasFailures()).toBe(false);
    expect(operation.completedCount()).toBe(1);
    expect(visible().entities.map(({ id }) => id)).toEqual(['b']);

    writes.undone.mockImplementationOnce(async (args) => {
      args.onWriteSettled?.({
        kind: 'notifications',
        result: { status: 'fulfilled', value: args.notificationIds },
      });
      return 'queued';
    });
    await operation.undo();
    expect(writes.undone).toHaveBeenCalledWith(
      expect.objectContaining({ notificationIds: ['n-a'] })
    );
  });

  it('marks an email done offline when it has no notifications to clear', async () => {
    const email: EmailEntity = {
      type: 'email',
      id: 'e',
      name: 'e',
      ownerId: 'viewer',
      isRead: true,
      isDraft: false,
      isImportant: true,
      done: false,
    };
    const operation = createRoot((dispose) => {
      const operation = createGraphqlDoneOperation({
        entities: [email],
        emailIds: ['e'],
        notificationIds: [],
        notificationIdsByEntity: new Map([[doneEntityKey(email), []]]),
        notificationEntities: [{ type: 'email', id: 'e' }],
        scopeChannelThreads: false,
      });
      cleanup.push(() => {
        operation.releaseGraphql();
        dispose();
      });
      return operation;
    });
    // The archive is durably queued; the entity-wide clear needs the server.
    writes.done.mockImplementationOnce(async (args) => {
      const error = offline();
      args.onWriteSettled?.({
        kind: 'email',
        id: 'e',
        result: { status: 'fulfilled', value: 'queued' },
      });
      args.onWriteSettled?.({
        kind: 'entity-notifications',
        result: { status: 'rejected', reason: error },
      });
      throw error;
    });

    await operation.execute();

    // No notification of this thread is known, so nothing is left to clear.
    expect(writes.done).toHaveBeenCalledOnce();
    expect(operation.hasFailures()).toBe(false);
    expect(operation.hasNoopRows()).toBe(false);
    expect(operation.completedCount()).toBe(1);

    writes.undone.mockImplementationOnce(async (args) => {
      args.onWriteSettled?.({
        kind: 'email',
        id: 'e',
        result: { status: 'fulfilled', value: 'queued' },
      });
      return 'queued';
    });
    await operation.undo();
    expect(writes.undone).toHaveBeenCalledWith(
      expect.objectContaining({ emailIds: ['e'], notificationIds: [] })
    );
  });

  it('still fails a server refusal without a second write', async () => {
    const { operation } = setup(false, ['a']);
    writes.done.mockReset();
    writes.done.mockImplementationOnce(async (args) => {
      const error = new CombinedError({
        graphQLErrors: [new GraphQLError('refused')],
      });
      args.onWriteSettled?.({
        kind: 'entity-notifications',
        result: { status: 'rejected', reason: error },
      });
      throw error;
    });

    await expect(operation.execute()).rejects.toBeInstanceOf(CombinedError);
    expect(writes.done).toHaveBeenCalledOnce();
    expect(operation.hasFailures()).toBe(true);
  });
});
