import {
  createClient,
  getOperationName,
  makeResult,
  type Operation,
} from '@urql/core';
import { addDays, addHours, startOfToday } from 'date-fns';
import { createRoot } from 'solid-js';
import { expect, it, vi } from 'vitest';
import { filter, map, pipe } from 'wonka';
import {
  createTaskPlannedSessionsQuery,
  type PlannedSession,
} from './planned-sessions';

const TASK = '0196a000-0000-7000-8000-0000000000a1';

function plannedSession(id: string, start: Date): PlannedSession {
  return {
    __typename: 'GraphqlPlannedSession',
    id,
    taskId: TASK,
    startsAt: start.toISOString(),
    endsAt: addHours(start, 1).toISOString(),
    minutes: 60,
    createdAt: start.toISOString(),
    updatedAt: start.toISOString(),
    task: null,
  };
}

const today = startOfToday();
const YESTERDAY = plannedSession('yesterday', addHours(addDays(today, -1), 9));
const EARLY_TODAY = plannedSession('early-today', today);
const TOMORROW = plannedSession('tomorrow', addHours(addDays(today, 1), 9));

/**
 * A server that refuses every document passing `from` with `refusal`, and
 * lists the task's sessions from any day to one that doesn't, as a server from
 * before `from` does.
 */
function server(refusal: string) {
  const operations: Operation[] = [];
  const client = createClient({
    url: 'http://example.test/graphql',
    exchanges: [
      () => (source) =>
        pipe(
          source,
          filter((operation) => operation.kind !== 'teardown'),
          map((operation) => {
            operations.push(operation);
            if (operation.variables && 'from' in operation.variables)
              return makeResult(operation, { errors: [{ message: refusal }] });
            return makeResult(operation, {
              data: {
                user: {
                  id: 'viewer',
                  taskPlannedSessions: {
                    sessions: [YESTERDAY, EARLY_TODAY, TOMORROW],
                    nextCursor: null,
                  },
                },
              },
            });
          })
        ),
    ],
  });
  const sent = () =>
    operations.map((operation) => [
      getOperationName(operation.query),
      operation.variables,
    ]);
  return { client, sent };
}

function read(client: ReturnType<typeof server>['client']) {
  return createRoot((dispose) => ({
    query: createTaskPlannedSessionsQuery(
      () => TASK,
      () => client
    ),
    dispose,
  }));
}

it('reads a server from before `from` without it, leaving out the sessions that ended before today', async () => {
  const { client, sent } = server(
    'Unknown argument "from" on field "taskPlannedSessions" of type "GraphqlUser".'
  );
  const { query, dispose } = read(client);
  try {
    await vi.waitFor(() =>
      expect(query.sessions().map(({ id }) => id)).toEqual([
        'early-today',
        'tomorrow',
      ])
    );
    expect(query.failed()).toBe(false);
    expect(sent()).toEqual([
      ['TaskPlannedSessions', { taskId: TASK, from: today.toISOString() }],
      ['TaskPlannedSessionsWithoutFrom', { taskId: TASK }],
    ]);
  } finally {
    dispose();
  }
});

it('lists nothing, without asking again, for a server that refuses the read for another reason', async () => {
  const { client, sent } = server(
    'Unknown field "taskPlannedSessions" on type "GraphqlUser".'
  );
  const { query, dispose } = read(client);
  try {
    await vi.waitFor(() => expect(query.failed()).toBe(true));
    expect(query.sessions()).toEqual([]);
    expect(sent().map(([name]) => name)).toEqual(['TaskPlannedSessions']);
  } finally {
    dispose();
  }
});
