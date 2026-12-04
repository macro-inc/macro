import { parseCacheRevision } from '@graphql-cache/protocol';
import {
  CombinedError,
  createClient,
  getOperationName,
  makeOperation,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { err, ok } from 'neverthrow';
import { describe, expect, it } from 'vitest';
import { filter, map, pipe } from 'wonka';
import {
  loggedTimeInput,
  plannedSessionsInput,
  windowOfDay,
  windowsOfSpan,
} from '../core/session-windows';
import type { PlannedSession, TimerListsHost } from './planned-sessions';
import { refusesStartSession, startTimer, stopTimer } from './timer';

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
/** The task's list as a server from before `from` lists it. */
const EARLIER_TASK_LIST = `TaskPlannedSessionsWithoutFromCacheWrite ${JSON.stringify(
  { taskId: TASK }
)}`;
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
 * A cache holding `reads` by operation and variables, `sessionRecord` as every
 * session's record (none when null), and the task's list fields; it records
 * every write, and later reads see it.
 */
function cache(
  reads: Record<string, unknown>,
  sessionRecord: PlannedSession | null = session
) {
  const writes: { list: string; generation: string; data: unknown }[] = [];
  const records: Record<string, unknown> = {
    PlannedSessionFields: sessionRecord ?? undefined,
    SoupItemPreviewFields: { __typename: 'GraphqlSoupDocument', id: TASK },
  };
  const host: TimerListsHost = {
    async readQuery({ operationName, variables }) {
      const data = reads[`${operationName} ${JSON.stringify(variables)}`];
      return data === undefined ? { kind: 'miss' } : { kind: 'hit', data };
    },
    async writeQuery({ operationName, variables, generation, data }) {
      const list = `${operationName} ${JSON.stringify(variables)}`;
      writes.push({ list, generation, data });
      reads[list] = data;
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
  const inputs: unknown[] = [];
  const client = createClient({
    url: 'http://example.test/graphql',
    exchanges: [
      () => (source) =>
        pipe(
          source,
          filter((operation) => operation.kind !== 'teardown'),
          map((operation) => {
            sent.push(getOperationName(operation.query) ?? '');
            inputs.push(operation.variables?.input);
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
  return { client, sent, inputs };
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

  it('takes the session it replaced off a task list read from a server from before `from`', async () => {
    const { host, writes } = cache({
      [EARLIER_TASK_LIST]: {
        user: {
          id: 'viewer',
          taskPlannedSessions: {
            sessions: [sessionRef(SESSION)],
            nextCursor: null,
          },
        },
      },
    });
    const { client } = server(() => stopReply(SESSION));

    await stopTimer({ timerId: TIMER }, { client, host, now: () => NOW });

    expect(writes.map(({ list, data }) => [list, data])).toEqual([
      [
        EARLIER_TASK_LIST,
        {
          user: {
            id: 'viewer',
            taskPlannedSessions: { sessions: [], nextCursor: null },
          },
        },
      ],
    ]);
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
    const { host, writes } = cache({}, null);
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

const REPLACED = {
  sessionId: SESSION,
  startsAt: session.startsAt,
  endsAt: session.endsAt,
};

const startReply = (
  stopped: Partial<{
    stoppedEntry: typeof entry | null;
    stoppedReplacedSession: typeof REPLACED | null;
  }> = {}
) => ({
  data: {
    startTimer: {
      timeTracking: {
        id: 'viewer',
        serverNow: entry.endedAt,
        runningTimer: null,
      },
      stoppedEntry: null,
      stoppedReplacedSession: null,
      stoppedTask: null,
      ...stopped,
    },
  },
});

/** The cached reads after a switch took the session off them. */
function readsWithoutSession(): Record<string, unknown> {
  return {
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
  };
}

describe('startTimer', () => {
  it('takes the session of the timer it stopped off the cached planned reads', async () => {
    const { host, writes } = cache(calendarReads());
    const { client } = server(() =>
      startReply({ stoppedEntry: entry, stoppedReplacedSession: REPLACED })
    );

    await startTimer(
      { id: 'next-timer', taskId: TASK },
      { client, host, now: () => NOW }
    );

    expect(writes.map(({ list }) => list).sort()).toEqual(
      [LOGGED, PLANNED, TASK_LIST].sort()
    );
  });

  it('puts a session it planned again back on the cached planned reads', async () => {
    const { host, writes } = cache(readsWithoutSession());
    const { client } = server(() => startReply());

    await startTimer(
      { id: 'restart', taskId: TASK, restoreSession: REPLACED },
      { client, host, now: () => NOW }
    );

    expect(
      Object.fromEntries(writes.map(({ list, data }) => [list, data]))
    ).toEqual({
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
    });
  });

  it('puts a session it planned again back on a task list read from a server from before `from`', async () => {
    const { host, writes } = cache({
      [EARLIER_TASK_LIST]: {
        user: {
          id: 'viewer',
          taskPlannedSessions: { sessions: [], nextCursor: null },
        },
      },
    });
    const { client } = server(() => startReply());

    await startTimer(
      { id: 'restart', taskId: TASK, restoreSession: REPLACED },
      { client, host, now: () => NOW }
    );

    expect(writes.map(({ list, data }) => [list, data])).toEqual([
      [
        EARLIER_TASK_LIST,
        {
          user: {
            id: 'viewer',
            taskPlannedSessions: {
              sessions: [sessionRef(SESSION)],
              nextCursor: null,
            },
          },
        },
      ],
    ]);
  });

  it('keeps a session it planned again off the task list once that session has ended before today', async () => {
    const nextDay = new Date(2026, 11, 9, 9);
    const nextDayList = `TaskPlannedSessionsCacheWrite ${JSON.stringify({
      taskId: TASK,
      from: new Date(2026, 11, 9).toISOString(),
    })}`;
    const { [PLANNED]: windowRead } = readsWithoutSession();
    const { host, writes } = cache({
      [PLANNED]: windowRead,
      [nextDayList]: {
        user: {
          id: 'viewer',
          taskPlannedSessions: { sessions: [], nextCursor: null },
        },
      },
    });
    const { client } = server(() => startReply());

    await startTimer(
      { id: 'restart', taskId: TASK, restoreSession: REPLACED },
      { client, host, now: () => nextDay }
    );

    expect(writes.map(({ list }) => list)).toEqual([PLANNED]);
  });

  it('leaves the restored session to the push when the cache no longer holds it', async () => {
    const { host, writes } = cache(readsWithoutSession(), null);
    const { client } = server(() => startReply());

    await startTimer(
      { id: 'restart', taskId: TASK, restoreSession: REPLACED },
      { client, host, now: () => NOW }
    );

    expect(writes).toEqual([]);
  });

  it('leaves the restored session to the push when the cache holds it at another span', async () => {
    const moved = {
      ...session,
      startsAt: new Date(2026, 11, 8, 14).toISOString(),
      endsAt: new Date(2026, 11, 8, 15).toISOString(),
    };
    const { host, writes } = cache(readsWithoutSession(), moved);
    const { client } = server(() => startReply());

    await startTimer(
      { id: 'restart', taskId: TASK, restoreSession: REPLACED },
      { client, host, now: () => NOW }
    );

    expect(writes).toEqual([]);
  });

  it('keeps both edits when a start takes one session off a list and puts another back on it', async () => {
    const reads: Record<string, unknown> = {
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
          taskPlannedSessions: {
            sessions: [sessionRef(OTHER_SESSION)],
            nextCursor: null,
          },
        },
      },
    };
    const { host } = cache(reads);
    const { client } = server(() =>
      startReply({
        stoppedReplacedSession: { ...REPLACED, sessionId: OTHER_SESSION },
      })
    );

    await startTimer(
      { id: 'restart', taskId: TASK, restoreSession: REPLACED },
      { client, host, now: () => NOW }
    );

    expect(reads).toEqual({
      [PLANNED]: {
        user: {
          id: 'viewer',
          plannedSessions: {
            sessions: [sessionRef(SESSION)],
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
    });
  });

  it('sends only the session fields the input takes, whatever the reply carried', async () => {
    const fromCache = { ...REPLACED, __typename: 'ReplacedPlannedSession' };
    const { client, inputs } = server(() => startReply());

    await startTimer(
      { id: 'restart', taskId: TASK, restoreSession: fromCache },
      { client }
    );

    expect(inputs).toHaveLength(1);
    expect(inputs[0]).toMatchObject({ restoreSession: REPLACED });
    expect(inputs[0]).not.toHaveProperty('restoreSession.__typename');
  });

  it('asks a server from before the replaced session without it, and still lists the entry', async () => {
    const { host, writes } = cache(calendarReads());
    const { client, sent, inputs } = server((operation) =>
      getOperationName(operation.query) === 'StartTimer'
        ? {
            data: undefined,
            error: refused('stoppedReplacedSession', 'StartTimerPayload'),
          }
        : startReply({ stoppedEntry: entry })
    );

    const result = await startTimer(
      { id: 'next-timer', taskId: TASK },
      { client, host, now: () => NOW }
    );

    expect(sent).toEqual(['StartTimer', 'StartTimerWithoutSession']);
    expect(inputs[1]).toEqual(inputs[0]);
    expect(result._unsafeUnwrap()).toMatchObject({
      kind: 'committed',
      data: { stoppedEntry: { id: TIMER }, stoppedReplacedSession: null },
    });
    expect(writes.map(({ list }) => list)).toEqual([LOGGED]);
  });
});

it('reads a refused session apart from other refusals', () => {
  const refusal = (code: string | undefined, message: string) =>
    err({ kind: 'refused' as const, code, message });
  const unknownField = (field: string) =>
    refusal(
      undefined,
      `Invalid value for argument "input", unknown field "${field}" of type "StartTimerInput"`
    );
  const notFound = refusal('NOT_FOUND', 'planned session not found');

  expect(
    refusesStartSession(unknownField('restoreSession'), 'restoreSession')
  ).toBe(true);
  expect(
    refusesStartSession(unknownField('plannedSessionId'), 'plannedSessionId')
  ).toBe(true);
  expect(
    refusesStartSession(unknownField('plannedSessionId'), 'restoreSession')
  ).toBe(false);
  expect(refusesStartSession(notFound, 'restoreSession')).toBe(true);
  expect(refusesStartSession(notFound, 'plannedSessionId')).toBe(true);
  expect(
    refusesStartSession(refusal('FORBIDDEN', 'not allowed'), 'restoreSession')
  ).toBe(false);
  expect(
    refusesStartSession(
      refusal('NOT_FOUND', 'task not found'),
      'plannedSessionId'
    )
  ).toBe(false);
  expect(
    refusesStartSession(ok({ kind: 'committed', data: null }), 'restoreSession')
  ).toBe(false);
});
