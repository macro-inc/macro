import { SYSTEM_PROPERTY_IDS } from '@app/features/property/identifiers';
import { optimisticContextOf } from '@graphql-cache/exchange/optimistic';
import { parseCacheRevision } from '@graphql-cache/protocol';
import type {
  DeletePlannedSessionMutation,
  LogPlannedSessionMutation,
  PlanTimeMutation,
  SoupPropertyFieldsFragment,
  UpdatePlannedSessionMutation,
} from '@service-storage/graphql/generated/graphql';
import { CombinedError, createClient, type Operation } from '@urql/core';
import { describe, expect, it } from 'vitest';
import { map, pipe } from 'wonka';
import { loggedTimeInput, windowOfDay } from '../core/session-windows';
import {
  logPlannedSession,
  movePlannedSession,
  type PlannedSession,
  plannedSessionLogUuid,
  plannedSessionMoveUuid,
  planTime,
  removePlannedSession,
} from './planned-sessions';
import type { TimeLoggedHost } from './time-entries';

const TASK = '0196a000-0000-7000-8000-0000000000a1';
const SESSION = '0196a000-0000-7000-8000-000000000101';
const AUTHOR = 'macro|author@example.com';
const NOW = new Date('2026-12-08T12:00:00.000Z');

const at = (month: number, date: number, hour: number, minute = 0) =>
  new Date(2026, month - 1, date, hour, minute);

function timeLogged(minutes: number): SoupPropertyFieldsFragment {
  return {
    id: 'time-logged-1',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.TIME_LOGGED,
    displayName: 'Time logged',
    dataType: 'NUMBER',
    isMultiSelect: false,
    specificEntityType: null,
    isSystem: true,
    isMetadata: false,
    value: { __typename: 'GraphqlNumberPropertyValue', numberValue: minutes },
  };
}

function session(start: Date, end: Date): PlannedSession {
  return {
    __typename: 'GraphqlPlannedSession',
    id: SESSION,
    taskId: TASK,
    startsAt: start.toISOString(),
    endsAt: end.toISOString(),
    minutes: Math.round((end.getTime() - start.getTime()) / 60_000),
    createdAt: NOW.toISOString(),
    updatedAt: NOW.toISOString(),
    task: null,
  };
}

/** A cache that holds the task's list fields and Time logged when `cached`. */
function host(cached: boolean): TimeLoggedHost {
  return {
    async readRecordsByKeys({ fragmentName, keys }) {
      const record = {
        SoupItemPreviewFields: { __typename: 'GraphqlSoupDocument', id: TASK },
        TimeLoggedTaskProperties: {
          __typename: 'GraphqlSoupDocument',
          id: TASK,
          properties: [timeLogged(30)],
        },
      }[fragmentName];
      return {
        revision: parseCacheRevision('1'),
        records: cached && record ? [{ recordKey: keys[0], record }] : [],
      };
    },
  };
}

/** A client whose writes all wait in the offline queue, recording what it was sent. */
function queuedClient() {
  const operations: Operation[] = [];
  const client = createClient({
    url: 'http://example.test/graphql',
    exchanges: [
      () => (source) =>
        pipe(
          source,
          map((operation) => {
            operations.push(operation);
            return {
              operation,
              stale: false,
              hasNext: false,
              extensions: {
                normalizedCacheMutationDisposition: {
                  kind: 'queued',
                  transactionId: 'queued',
                },
              },
            };
          })
        ),
    ],
  });
  return { client, operations };
}

function sent(operations: Operation[]) {
  const [operation] = operations;
  const optimistic = optimisticContextOf(operation);
  if (!optimistic || !operation.variables) {
    throw new Error('the write must be optimistic, with variables');
  }
  return { variables: operation.variables, optimistic };
}

/** Each link patch as the list it changes and how. */
function patches(operations: Operation[]) {
  return sent(operations).optimistic.linkPatches.map((patch) => ({
    list: `${patch.operationName}${patch.recordRoot ? '' : ` ${patch.variablesJson}`}`,
    field: patch.path.at(-1),
    change: `${patch.operation.kind} ${patch.operation.entityKey}`,
  }));
}

const plannedWindow = (from: Date, to: Date) =>
  `PlannedSessions ${JSON.stringify({ input: { from: from.toISOString(), to: to.toISOString() } })}`;
const FIRST_WINDOW = plannedWindow(at(10, 5, 0), at(11, 30, 0));
const SECOND_WINDOW = plannedWindow(at(11, 30, 0), new Date(2027, 0, 25));
const taskList = (from: Date) =>
  `TaskPlannedSessions ${JSON.stringify({ taskId: TASK, from: from.toISOString() })}`;
const TASK_LIST = taskList(at(12, 8, 0));
/** The task's list as a server from before `from` lists it. */
const EARLIER_TASK_LIST = `TaskPlannedSessionsWithoutFrom ${JSON.stringify({ taskId: TASK })}`;

describe('planTime', () => {
  it('lists the new block in its window and its task at once, linked to the cached task', async () => {
    const { client, operations } = queuedClient();
    const result = await planTime(
      {
        taskId: TASK,
        startsAt: at(12, 8, 14, 0),
        endsAt: at(12, 8, 15, 0),
        id: SESSION,
      },
      { client, host: host(true), now: () => NOW }
    );
    expect(result._unsafeUnwrap()).toEqual({ kind: 'queued' });

    const { variables, optimistic } = sent(operations);
    expect(variables).toEqual({
      input: {
        id: SESSION,
        taskId: TASK,
        startsAt: at(12, 8, 14).toISOString(),
        endsAt: at(12, 8, 15).toISOString(),
      },
    });
    expect(optimistic.uuid).toBe(SESSION);
    const response = optimistic.optimisticResponse as PlanTimeMutation;
    expect(response.planTime.session).toEqual({
      ...session(at(12, 8, 14), at(12, 8, 15)),
      task: { __typename: 'GraphqlSoupDocument', id: TASK },
    });
    expect(patches(operations)).toEqual([
      {
        list: SECOND_WINDOW,
        field: { field: 'sessions' },
        change: `prependUnique GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: TASK_LIST,
        field: { field: 'sessions' },
        change: `prependUnique GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: EARLIER_TASK_LIST,
        field: { field: 'sessions' },
        change: `prependUnique GraphqlPlannedSession:${SESSION}`,
      },
    ]);
  });

  it('lists a block across a window edge in both windows', async () => {
    const { client, operations } = queuedClient();
    await planTime(
      { taskId: TASK, startsAt: at(11, 29, 23), endsAt: at(11, 30, 1) },
      { client, host: host(true), now: () => at(11, 29, 12) }
    );
    expect(patches(operations).map((patch) => patch.list)).toEqual([
      FIRST_WINDOW,
      SECOND_WINDOW,
      taskList(at(11, 29, 0)),
      EARLIER_TASK_LIST,
    ]);
  });

  it("lists a block that ended earlier today in its task, which reads from today's start", async () => {
    const { client, operations } = queuedClient();
    await planTime(
      { taskId: TASK, startsAt: at(12, 8, 9), endsAt: at(12, 8, 10) },
      { client, host: host(true), now: () => NOW }
    );
    expect(patches(operations).map((patch) => patch.list)).toEqual([
      SECOND_WINDOW,
      TASK_LIST,
      EARLIER_TASK_LIST,
    ]);
  });

  it('leaves a block that ended before today out of its task, which no longer lists it', async () => {
    const { client, operations } = queuedClient();
    await planTime(
      { taskId: TASK, startsAt: at(12, 7, 14), endsAt: at(12, 7, 15) },
      { client, host: host(true), now: () => NOW }
    );
    expect(patches(operations).map((patch) => patch.list)).toEqual([
      SECOND_WINDOW,
    ]);
  });

  it('keeps instants to the minute and leaves an uncached task to the reply', async () => {
    const { client, operations } = queuedClient();
    await planTime(
      {
        taskId: TASK,
        startsAt: new Date(at(12, 8, 14).getTime() + 42_000),
        endsAt: new Date(at(12, 8, 15).getTime() + 42_000),
      },
      { client, host: host(false), now: () => NOW }
    );
    const { variables, optimistic } = sent(operations);
    expect(variables.input.startsAt).toBe(at(12, 8, 14).toISOString());
    expect(
      (optimistic.optimisticResponse as PlanTimeMutation).planTime.session?.task
    ).toBeNull();
    expect(optimistic.uuid).toBe(variables.input.id);
  });
});

describe('movePlannedSession', () => {
  it('moves the block between the windows of its old and new spans, one queued move per session', async () => {
    const { client, operations } = queuedClient();
    await movePlannedSession(
      {
        session: session(at(11, 29, 14), at(11, 29, 15)),
        startsAt: at(12, 1, 9),
        endsAt: at(12, 1, 11),
      },
      { client, host: host(true), now: () => NOW }
    );
    const { variables, optimistic } = sent(operations);
    expect(variables).toEqual({
      input: {
        id: SESSION,
        startsAt: at(12, 1, 9).toISOString(),
        endsAt: at(12, 1, 11).toISOString(),
      },
    });
    expect(
      (optimistic.optimisticResponse as UpdatePlannedSessionMutation)
        .updatePlannedSession.session
    ).toEqual({
      __typename: 'GraphqlPlannedSession',
      id: SESSION,
      startsAt: at(12, 1, 9).toISOString(),
      endsAt: at(12, 1, 11).toISOString(),
      minutes: 120,
      updatedAt: NOW.toISOString(),
    });
    expect(patches(operations)).toEqual([
      {
        list: FIRST_WINDOW,
        field: { field: 'sessions' },
        change: `remove GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: SECOND_WINDOW,
        field: { field: 'sessions' },
        change: `prependUnique GraphqlPlannedSession:${SESSION}`,
      },
    ]);
    expect(optimistic.uuid).toBe(plannedSessionMoveUuid(SESSION));
    expect(plannedSessionMoveUuid(SESSION)).not.toBe(
      plannedSessionMoveUuid('0196a000-0000-7000-8000-000000000102')
    );
  });

  it('patches no list for a move inside one window', async () => {
    const { client, operations } = queuedClient();
    await movePlannedSession(
      {
        session: session(at(12, 8, 14), at(12, 8, 15)),
        startsAt: at(12, 10, 14),
        endsAt: at(12, 10, 15),
      },
      { client, host: host(true), now: () => NOW }
    );
    expect(patches(operations)).toEqual([]);
  });

  it("lists a block moved from before today in its task, which reads from today's start", async () => {
    const { client, operations } = queuedClient();
    await movePlannedSession(
      {
        session: session(at(12, 7, 14), at(12, 7, 15)),
        startsAt: at(12, 9, 9),
        endsAt: at(12, 9, 10),
      },
      { client, host: host(true), now: () => NOW }
    );
    expect(patches(operations)).toEqual([
      {
        list: TASK_LIST,
        field: { field: 'sessions' },
        change: `prependUnique GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: EARLIER_TASK_LIST,
        field: { field: 'sessions' },
        change: `prependUnique GraphqlPlannedSession:${SESSION}`,
      },
    ]);
  });

  it('takes a block moved to before today out of its task', async () => {
    const { client, operations } = queuedClient();
    await movePlannedSession(
      {
        session: session(at(12, 8, 14), at(12, 8, 15)),
        startsAt: at(12, 6, 9),
        endsAt: at(12, 6, 10),
      },
      { client, host: host(true), now: () => NOW }
    );
    expect(patches(operations)).toEqual([
      {
        list: TASK_LIST,
        field: { field: 'sessions' },
        change: `remove GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: EARLIER_TASK_LIST,
        field: { field: 'sessions' },
        change: `remove GraphqlPlannedSession:${SESSION}`,
      },
    ]);
  });
  it('returns an error when moving a planned session fails so the caller reports rollback', async () => {
    const client = createClient({
      url: 'http://example.test/graphql',
      exchanges: [
        () => (source) =>
          pipe(
            source,
            map((operation) => ({
              operation,
              stale: false,
              hasNext: false,
              error: new CombinedError({
                networkError: new Error('Offline refusal'),
              }),
            }))
          ),
      ],
    });
    const result = await movePlannedSession(
      {
        session: session(at(12, 8, 12), at(12, 8, 13)),
        startsAt: at(12, 8, 14),
        endsAt: at(12, 8, 15),
      },
      { client, host: host(true), now: () => NOW }
    );
    expect(result.isErr()).toBe(true);
  });
});

describe('removePlannedSession', () => {
  it('takes the block out of its window and its task', async () => {
    const { client, operations } = queuedClient();
    await removePlannedSession(
      { session: session(at(12, 8, 14), at(12, 8, 15)) },
      { client, host: host(true), now: () => NOW }
    );
    const { variables, optimistic } = sent(operations);
    expect(variables).toEqual({ input: { id: SESSION, taskId: TASK } });
    expect(
      (optimistic.optimisticResponse as DeletePlannedSessionMutation)
        .deletePlannedSession.deletedSessionId
    ).toBe(SESSION);
    expect(patches(operations)).toEqual([
      {
        list: SECOND_WINDOW,
        field: { field: 'sessions' },
        change: `remove GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: TASK_LIST,
        field: { field: 'sessions' },
        change: `remove GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: EARLIER_TASK_LIST,
        field: { field: 'sessions' },
        change: `remove GraphqlPlannedSession:${SESSION}`,
      },
    ]);
  });
});

describe('logPlannedSession', () => {
  it('turns the block into an entry of its span and day, moving Time logged at once', async () => {
    const { client, operations } = queuedClient();
    const planned = session(at(12, 8, 10), at(12, 8, 11));
    await logPlannedSession(
      { session: planned, userId: AUTHOR, timeZone: 'America/New_York' },
      { client, host: host(true), now: () => NOW }
    );
    const { variables, optimistic } = sent(operations);
    expect(variables).toEqual({
      input: { id: SESSION, timeZone: 'America/New_York' },
    });
    const response = optimistic.optimisticResponse as LogPlannedSessionMutation;
    expect(response.logPlannedSession.entry).toMatchObject({
      id: SESSION,
      taskId: TASK,
      userId: AUTHOR,
      date: '2026-12-08',
      minutes: 60,
      startedAt: planned.startsAt,
      endedAt: planned.endsAt,
      source: 'MANUAL',
    });
    expect(response.logPlannedSession.replacedSessionId).toBe(SESSION);
    expect(response.logPlannedSession.task?.properties).toEqual([
      timeLogged(90),
    ]);
    const logged = `LoggedTime ${JSON.stringify({
      input: loggedTimeInput(windowOfDay('2026-12-08')),
    })}`;
    expect(patches(operations)).toEqual([
      {
        list: SECOND_WINDOW,
        field: { field: 'sessions' },
        change: `remove GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: TASK_LIST,
        field: { field: 'sessions' },
        change: `remove GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: EARLIER_TASK_LIST,
        field: { field: 'sessions' },
        change: `remove GraphqlPlannedSession:${SESSION}`,
      },
      {
        list: logged,
        field: { field: 'entries' },
        change: `prependUnique GraphqlTimeEntry:${SESSION}`,
      },
      {
        list: logged,
        field: { field: 'tasks' },
        change: `prependUnique GraphqlSoupDocument:${TASK}`,
      },
    ]);
    expect(optimistic.uuid).toBe(plannedSessionLogUuid(SESSION));
    expect(optimistic.uuid).not.toBe(SESSION);
  });
});
