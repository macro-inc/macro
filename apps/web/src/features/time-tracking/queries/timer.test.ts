import type { StartTimerMutation } from '@service-storage/graphql/generated/graphql';
import { createClient, type Exchange, makeResult } from '@urql/core';
import { getOperationAST } from 'graphql';
import { err, ok } from 'neverthrow';
import { expect, it } from 'vitest';
import { filter, map, pipe } from 'wonka';
import { refusesStartSession, startTimer } from './timer';

type Reply = {
  data?: Record<string, unknown>;
  errors?: Array<{ message: string }>;
};

const REPLY: StartTimerMutation['startTimer'] = {
  timeTracking: { id: 'tracking', serverNow: '', runningTimer: null },
  stoppedEntry: null,
  stoppedTask: null,
  stoppedReplacedSession: null,
};
const REPLACED = {
  sessionId: 'session-1',
  startsAt: '2026-11-23T09:00:00.000Z',
  endsAt: '2026-11-23T10:00:00.000Z',
};

/** A client whose server answers each request with the next scripted reply. */
function fakeClient(replies: Reply[]) {
  const sent: Array<{ operation: string | undefined; input: unknown }> = [];
  const server: Exchange = () => (operations$) =>
    pipe(
      operations$,
      filter((operation) => operation.kind === 'mutation'),
      map((operation) => {
        sent.push({
          operation: getOperationAST(operation.query)?.name?.value,
          input: operation.variables?.input,
        });
        return makeResult(operation, replies.shift() ?? {});
      })
    );
  const client = createClient({
    url: 'http://localhost/graphql',
    exchanges: [server],
  });
  return { client, sent };
}

it('starts through the document without the replaced session on a server that predates it', async () => {
  const { stoppedReplacedSession: _, ...older } = REPLY;
  const { client, sent } = fakeClient([
    {
      errors: [
        {
          message:
            'Unknown field "stoppedReplacedSession" on type "StartTimerPayload". Did you mean "stoppedReplacedSessionId"?',
        },
      ],
    },
    { data: { startTimer: older } },
  ]);

  const started = await startTimer(
    { id: 'timer-1', taskId: 'task-a' },
    { client }
  );

  expect(sent.map((request) => request.operation)).toEqual([
    'StartTimer',
    'StartTimerWithoutReplacedSession',
  ]);
  expect(sent[1]?.input).toEqual(sent[0]?.input);
  expect(started._unsafeUnwrap()).toEqual({ kind: 'committed', data: REPLY });
});

it('sends only the session fields the input takes, whatever the reply carried', async () => {
  const fromCache = { ...REPLACED, __typename: 'ReplacedPlannedSession' };
  const { client, sent } = fakeClient([{ data: { startTimer: REPLY } }]);

  await startTimer(
    { id: 'timer-1', taskId: 'task-a', restoreSession: fromCache },
    { client }
  );

  expect(sent).toHaveLength(1);
  expect(sent[0]?.input).toMatchObject({ restoreSession: REPLACED });
  expect(sent[0]?.input).not.toHaveProperty('restoreSession.__typename');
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
    refusesStartSession(
      ok({ kind: 'committed', data: REPLY }),
      'restoreSession'
    )
  ).toBe(false);
});
