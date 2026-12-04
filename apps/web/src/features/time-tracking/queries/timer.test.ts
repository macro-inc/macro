import { parseCacheRevision } from '@graphql-cache/protocol';
import {
  CombinedError,
  createClient,
  getOperationName,
  makeOperation,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { describe, expect, it } from 'vitest';
import { filter, map, pipe } from 'wonka';
import {
  loggedTimeInput,
  plannedSessionsInput,
  windowOfDay,
  windowsOfSpan,
} from '../core/session-windows';
import type { PlannedSession, TimerListsHost } from './planned-sessions';
import { startTimer, stopTimer } from './timer';

const TASK = '0196a000-0000-7000-8000-0000000000a1';
const SESSION = '0196a000-0000-7000-8000-000000000101';
const OTHER_SESSION = '0196a000-0000-7000-8000-000000000102';
const TIMER = '0196a000-0000-7000-8000-000000000201';
const EARLIER_ENTRY = '0196a000-0000-7000-8000-000000000202';
const GENERATION = 'generation-1';
const DAY = '2026-12-08';

const session: PlannedSession = {
  __typename: 'GraphqlPlannedSession',
  id: SESSION,
  taskId: TASK,
  startsAt: new Date(2026, 11, 8, 10).toISOString(),
  endsAt: new Date(2026, 11, 8, 11).toISOString(),
  minutes: 60,
  createdAt: '2026-12-01T12:00:00.000Z',
  updatedAt: '2026-12-01T12:00:00.000Z',
  task: null,
};

const entry = {
  __typename: 'GraphqlTimeEntry',
  id: TIMER,
  taskId: TASK,
  date: DAY,
  minutes: 58,
  startedAt: new Date(2026, 11, 8, 10, 2).toISOString(),
  endedAt: new Date(2026, 11, 8, 11).toISOString(),
};

const [sessionWindow] = windowsOfSpan(session);
const PLANNED = `PlannedSessionsCacheWrite ${JSON.stringify({
  input: plannedSessionsInput(sessionWindow),
})}`;
const NOW = new Date(2026, 11, 8, 11, 30);
const TASK_LIST = `TaskPlannedSessionsCacheWrite ${JSON.stringify({
  taskId: TASK,
  from: new Date(2026, 11, 8).toISOString(),
})}`;
const LOGGED = `LoggedTimeCacheWrite ${JSON.stringify({
  input: loggedTimeInput(windowOfDay(DAY)),
})}`;

const sessionRef = (id: string) => ({
  __typename: 'GraphqlPlannedSession',
  id,
});

/** The calendar's cached reads of the session's window, its task, and the day's logged time. */
function calendarReads(): Record<string, unknown> {
  return {
    [PLANNED]: {
      user: {
        id: 'viewer',
        plannedSessions: {
          sessions: [sessionRef(SESSION), sessionRef(OTHER_SESSION)],
          complete: true,
        },
      },
    },
    [TASK_LIST]: {
      user: {
        id: 'viewer',
        taskPlannedSessions: {
          sessions: [sessionRef(SESSION)],
          nextCursor: null,
        },
      },
    },
    [LOGGED]: {
      user: {
        id: 'viewer',
        loggedTime: {
          entries: [{ __typename: 'GraphqlTimeEntry', id: EARLIER_ENTRY }],
          tasks: [],
          complete: true,
        },
      },
    },
  };
}

/**
 * A cache holding `reads` by operation and variables, the session's record
 * when `sessionCached`, and the task's list fields; it records every write.
 */
function cache(reads: Record<string, unknown>, sessionCached = true) {
  const writes: { list: string; generation: string; data: unknown }[] = [];
  const records: Record<string, unknown> = {
    PlannedSessionFields: sessionCached ? session : undefined,
    SoupItemPreviewFields: { __typename: 'GraphqlSoupDocument', id: TASK },
  };
  const host: TimerListsHost = {
    async readQuery({ operationName, variables }) {
      const data = reads[`${operationName} ${JSON.stringify(variables)}`];
      return data === undefined ? { kind: 'miss' } : { kind: 'hit', data };
    },
    async writeQuery({ operationName, variables, generation, data }) {
      writes.push({
        list: `${operationName} ${JSON.stringify(variables)}`,
        generation,
        data,
      });
      return {
        affectedOps: [],
        revision: parseCacheRevision('2'),
        revisionAdvanced: true,
        changed: [],
        reset: false,
      };
    },
    async readRecordsByKeys({ fragmentName, keys }) {
      const record = records[fragmentName];
      return {
        revision: parseCacheRevision('1'),
        records: record ? [{ recordKey: keys[0], record }] : [],
      };
    },
  };
  return { host, writes };
}

/** A server that answers each write with `answer`, in a cache session, recording what it was sent. */
function server(
  answer: (operation: Operation) => Pick<OperationResult, 'data' | 'error'>
) {
  const sent: string[] = [];
  const client = createClient({
    url: 'http://example.test/graphql',
    exchanges: [
      () => (source) =>
        pipe(
          source,
          filter((operation) => operation.kind !== 'teardown'),
          map((operation) => {
            sent.push(getOperationName(operation.query) ?? '');
            return {
              operation: makeOperation(operation.kind, operation, {
                ...operation.context,
                cacheSessionGeneration: GENERATION,
              }),
              stale: false,
              hasNext: false,
              ...answer(operation),
            };
          })
        ),
    ],
  });
  return { client, sent };
}

const refused = (field: string, type: string) =>
  new CombinedError({
    graphQLErrors: [{ message: `Unknown field "${field}" on type "${type}".` }],
  });

const stopReply = (replacedSessionId: string | null) => ({
  data: {
    stopTimer: {
      timeTracking: {
        id: 'viewer',
        serverNow: entry.endedAt,
        runningTimer: null,
      },
      entry,
      replacedSessionId,
      task: null,
    },
  },
});

describe('stopTimer', () => {
  it('lists the entry on its day and takes the session it replaced off the cached planned reads', async () => {
    const { host, writes } = cache(calendarReads());
    const { client } = server(() => stopReply(SESSION));

    const result = await stopTimer(
      { timerId: TIMER },
      { client, host, now: () => NOW }
    );

    expect(result._unsafeUnwrap()).toMatchObject({
      kind: 'committed',
      data: { replacedSessionId: SESSION },
    });
    expect(writes.map(({ generation }) => generation)).toEqual([
      GENERATION,
      GENERATION,
      GENERATION,
    ]);
    expect(
      Object.fromEntries(writes.map(({ list, data }) => [list, data]))
    ).toEqual({
      [LOGGED]: {
        user: {
          id: 'viewer',
          loggedTime: {
            entries: [
              { __typename: 'GraphqlTimeEntry', id: TIMER },
              { __typename: 'GraphqlTimeEntry', id: EARLIER_ENTRY },
            ],
            tasks: [{ __typename: 'GraphqlSoupDocument', id: TASK }],
            complete: true,
          },
        },
      },
      [PLANNED]: {
        user: {
          id: 'viewer',
          plannedSessions: {
            sessions: [sessionRef(OTHER_SESSION)],
            complete: true,
          },
        },
      },
      [TASK_LIST]: {
        user: {
          id: 'viewer',
          taskPlannedSessions: { sessions: [], nextCursor: null },
        },
      },
    });
  });

  it('asks a server from before planned sessions without the replaced session, and still lists the entry', async () => {
    const { host, writes } = cache(calendarReads());
    const { client, sent } = server((operation) =>
      getOperationName(operation.query) === 'StopTimer'
        ? {
            data: undefined,
            error: refused('replacedSessionId', 'StopTimerPayload'),
          }
        : stopReply(null)
    );

    const result = await stopTimer(
      { timerId: TIMER },
      { client, host, now: () => NOW }
    );

    expect(sent).toEqual(['StopTimer', 'StopTimerWithoutSession']);
    expect(result._unsafeUnwrap()).toMatchObject({
      kind: 'committed',
      data: { entry: { id: TIMER }, replacedSessionId: null },
    });
    expect(writes.map(({ list }) => list)).toEqual([LOGGED]);
  });

  it('leaves alone the reads the cache does not hold and a session it never read', async () => {
    const { host, writes } = cache({}, false);
    const { client } = server(() => stopReply(SESSION));

    await stopTimer({ timerId: TIMER }, { client, host, now: () => NOW });

    expect(writes).toEqual([]);
  });

  it('writes nothing for a stop the server refused', async () => {
    const { host, writes } = cache(calendarReads());
    const { client } = server(() => ({
      data: undefined,
      error: new CombinedError({
        graphQLErrors: [
          { message: 'timer not found', extensions: { code: 'NOT_FOUND' } },
        ],
      }),
    }));

    const result = await stopTimer(
      { timerId: TIMER },
      { client, host, now: () => NOW }
    );

    expect(result.isErr()).toBe(true);
    expect(writes).toEqual([]);
  });
});

describe('startTimer', () => {
  it('takes the session of the timer it stopped off the cached planned reads', async () => {
    const { host, writes } = cache(calendarReads());
    const { client } = server(() => ({
      data: {
        startTimer: {
          timeTracking: {
            id: 'viewer',
            serverNow: entry.endedAt,
            runningTimer: null,
          },
          stoppedEntry: entry,
          stoppedReplacedSessionId: SESSION,
          stoppedTask: null,
        },
      },
    }));

    await startTimer(
      { id: 'next-timer', taskId: TASK },
      { client, host, now: () => NOW }
    );

    expect(writes.map(({ list }) => list).sort()).toEqual(
      [LOGGED, PLANNED, TASK_LIST].sort()
    );
  });
});
