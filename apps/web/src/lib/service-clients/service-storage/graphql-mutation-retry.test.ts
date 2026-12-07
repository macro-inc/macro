import { CombinedError } from '@urql/core';
import { describe, expect, it } from 'vitest';
import { shouldRetryGraphqlMutation } from './graphql-mutation-retry';
import { retryLegacyTaskStatus } from './graphql-task-status-compatibility';

describe('GraphQL mutation retries', () => {
  it.each([
    [400, false],
    [401, false],
    [403, false],
    [404, false],
    [429, false],
    [200, false],
    [500, true],
    [503, true],
  ])('handles a network error with HTTP %s', (status, expected) => {
    expect(
      shouldRetryGraphqlMutation(
        new CombinedError({
          networkError: new Error('request failed'),
          response: new Response(null, { status }),
        })
      )
    ).toBe(expected);
  });

  it('requires a network error to retry an HTTP response', () => {
    expect(
      shouldRetryGraphqlMutation(
        new CombinedError({
          response: new Response(null, { status: 503 }),
        })
      )
    ).toBe(false);
  });

  it('ignores legacy GraphQL retry metadata on an HTTP error', () => {
    expect(
      shouldRetryGraphqlMutation(
        new CombinedError({
          graphQLErrors: [
            { message: 'read failed', extensions: { retryable: true } },
          ],
          response: new Response(null, { status: 400 }),
        })
      )
    ).toBe(false);
  });

  it('keeps transport failures retryable', () => {
    expect(
      shouldRetryGraphqlMutation(
        new CombinedError({ networkError: new Error('connection lost') })
      )
    ).toBe(true);
  });

  it.each(['INVALID', 'UNAUTHORIZED', 'DRAFT_ALREADY_SENT', 'INTERNAL'])(
    'does not retry %s even with legacy server permission',
    (code) => {
      expect(
        shouldRetryGraphqlMutation(
          new CombinedError({
            graphQLErrors: [
              { message: 'failed', extensions: { code, retryable: true } },
            ],
          })
        )
      ).toBe(false);
    }
  );

  it('does not let a transport error override an application rejection', () => {
    expect(
      shouldRetryGraphqlMutation(
        new CombinedError({
          graphQLErrors: [
            { message: 'failed', extensions: { retryable: true } },
          ],
          networkError: new Error('connection lost'),
          response: new Response(null, { status: 503 }),
        })
      )
    ).toBe(false);
  });

  it('retries an appearance save only when the old server cannot execute it', () => {
    const mutation = {
      transactionId: '1',
      uuid: crypto.randomUUID(),
      operationName: 'SetEntityAppearance',
    };
    const oldSchema = new CombinedError({
      graphQLErrors: [
        { message: 'Unknown type "SetEntityAppearanceInput"' },
        {
          message:
            'Unknown field "setEntityAppearance" on type "CompleteMutationRoot".',
        },
      ],
    });
    expect(shouldRetryGraphqlMutation(oldSchema, mutation)).toBe(true);
    expect(
      shouldRetryGraphqlMutation(oldSchema, {
        ...mutation,
        operationName: 'MoveEntities',
      })
    ).toBe(false);
    expect(
      shouldRetryGraphqlMutation(
        new CombinedError({
          graphQLErrors: [{ message: 'invalid entity mutation input' }],
        }),
        mutation
      )
    ).toBe(false);
  });

  describe('email draft writes', () => {
    const fault = (code: string) =>
      new CombinedError({
        graphQLErrors: [{ message: 'failed', extensions: { code } }],
      });
    const write = (operationName = 'SaveEmailDraft') => ({
      transactionId: '1',
      uuid: crypto.randomUUID(),
      operationName,
    });

    it.each(['SaveEmailDraft', 'DeleteEmailDraft'])(
      'retries a server fault on %s twice, then gives up',
      (operationName) => {
        const mutation = write(operationName);
        expect(shouldRetryGraphqlMutation(fault('INTERNAL'), mutation)).toBe(
          true
        );
        expect(shouldRetryGraphqlMutation(fault('INTERNAL'), mutation)).toBe(
          true
        );
        expect(shouldRetryGraphqlMutation(fault('INTERNAL'), mutation)).toBe(
          false
        );
      }
    );

    it('retries a busy inbox on a draft write within the same budget', () => {
      const mutation = write();
      expect(shouldRetryGraphqlMutation(fault('INBOX_BUSY'), mutation)).toBe(
        true
      );
      expect(shouldRetryGraphqlMutation(fault('INTERNAL'), mutation)).toBe(
        true
      );
      expect(shouldRetryGraphqlMutation(fault('INBOX_BUSY'), mutation)).toBe(
        false
      );
      expect(
        shouldRetryGraphqlMutation(
          fault('INBOX_BUSY'),
          write('SetEmailThreadArchived')
        )
      ).toBe(false);
    });

    it('counts each write by itself', () => {
      const first = write();
      shouldRetryGraphqlMutation(fault('INTERNAL'), first);
      shouldRetryGraphqlMutation(fault('INTERNAL'), first);
      expect(shouldRetryGraphqlMutation(fault('INTERNAL'), write())).toBe(true);
    });

    it('starts counting again after a different failure', () => {
      const mutation = write();
      shouldRetryGraphqlMutation(fault('INTERNAL'), mutation);
      shouldRetryGraphqlMutation(fault('INTERNAL'), mutation);
      // An unavailable server is retried on its own budget.
      expect(
        shouldRetryGraphqlMutation(
          new CombinedError({
            networkError: new Error('request failed'),
            response: new Response(null, { status: 503 }),
          }),
          mutation
        )
      ).toBe(true);
      expect(shouldRetryGraphqlMutation(fault('INTERNAL'), mutation)).toBe(
        true
      );
    });

    it.each(['INVALID', 'DRAFT_VERSION_CONFLICT', 'DRAFT_ALREADY_SENT'])(
      'does not retry a %s refusal',
      (code) => {
        expect(shouldRetryGraphqlMutation(fault(code), write())).toBe(false);
      }
    );

    it('does not retry a server fault on any other mutation', () => {
      expect(
        shouldRetryGraphqlMutation(
          fault('INTERNAL'),
          write('SetEmailThreadArchived')
        )
      ).toBe(false);
    });
  });

  describe('channel writes', () => {
    const write = (operationName: string) => ({
      transactionId: '1',
      uuid: crypto.randomUUID(),
      operationName,
    });
    const unavailable = new CombinedError({
      graphQLErrors: [
        {
          message: 'the written message could not be read back',
          extensions: { code: 'SERVICE_UNAVAILABLE' },
        },
      ],
    });

    it.each(['SendChannelMessage', 'DeleteChannelMessage'])(
      'replays %s the server could not answer',
      (operationName) => {
        expect(
          shouldRetryGraphqlMutation(unavailable, write(operationName))
        ).toBe(true);
      }
    );

    // A replay compares the old request with what another device wrote since
    // and writes the old content or reaction back.
    it.each(['EditChannelMessage', 'ReactToChannelMessage'])(
      'does not replay %s, which could undo a newer write',
      (operationName) => {
        expect(
          shouldRetryGraphqlMutation(unavailable, write(operationName))
        ).toBe(false);
      }
    );

    it.each([
      'FORBIDDEN',
      'BAD_USER_INPUT',
      'CONFLICT',
      'INTERNAL_SERVER_ERROR',
    ])('does not retry a %s refusal', (code) => {
      expect(
        shouldRetryGraphqlMutation(
          new CombinedError({
            graphQLErrors: [{ message: 'refused', extensions: { code } }],
          }),
          write('SendChannelMessage')
        )
      ).toBe(false);
    });

    it('does not retry an unavailable server on another mutation', () => {
      expect(
        shouldRetryGraphqlMutation(unavailable, write('SetEmailThreadArchived'))
      ).toBe(false);
    });
  });

  describe('calendar writes', () => {
    const answer = (...retryable: boolean[]) =>
      new CombinedError({
        graphQLErrors: retryable.map((flag) => ({
          message: flag ? 'try again' : 'refused',
          extensions: {
            code: flag ? 'retryable' : 'read_only',
            retryable: flag,
          },
        })),
      });
    const write = (operationName = 'CreateCalendarEvent') => ({
      transactionId: '1',
      uuid: crypto.randomUUID(),
      operationName,
    });

    it.each(['CreateCalendarEvent', 'DeleteCalendarEvent'])(
      'retries a failure the calendar marks retryable on %s twice, then gives up',
      (operationName) => {
        const mutation = write(operationName);
        expect(shouldRetryGraphqlMutation(answer(true), mutation)).toBe(true);
        expect(shouldRetryGraphqlMutation(answer(true), mutation)).toBe(true);
        expect(shouldRetryGraphqlMutation(answer(true), mutation)).toBe(false);
      }
    );

    it('does not retry a refusal, alone or beside a retryable failure', () => {
      expect(shouldRetryGraphqlMutation(answer(false), write())).toBe(false);
      expect(shouldRetryGraphqlMutation(answer(true, false), write())).toBe(
        false
      );
    });

    it.each([
      'UpdateCalendarEvent',
      'RespondToCalendarEvent',
      'InviteCalendarEventGuests',
      'SetCalendarColor',
      'SendTeamAgentMail',
    ])(
      'fails a retryable failure on %s at once, so its caller reports it',
      (operationName) => {
        expect(
          shouldRetryGraphqlMutation(answer(true), write(operationName))
        ).toBe(false);
      }
    );
  });

  it('does not retry a response that also contains a permanent rejection', () => {
    expect(
      shouldRetryGraphqlMutation(
        new CombinedError({
          graphQLErrors: [
            { message: 'read failed', extensions: { retryable: true } },
            { message: 'forbidden', extensions: { code: 'UNAUTHORIZED' } },
          ],
        })
      )
    ).toBe(false);
  });
});

describe('task dependency contention retries', () => {
  const busy = new CombinedError({
    graphQLErrors: [
      {
        message: 'retry',
        extensions: { code: 'DEPENDENCY_BUSY', retryable: true },
      },
    ],
  });

  it('retries a state replacement twice then releases the queue', () => {
    const mutation = {
      uuid: 'task-busy',
      transactionId: '91',
      operationName: 'SetTaskProperty',
    };
    expect(shouldRetryGraphqlMutation(busy, mutation)).toBe(true);
    expect(shouldRetryGraphqlMutation(busy, mutation)).toBe(true);
    expect(shouldRetryGraphqlMutation(busy, mutation)).toBe(false);
  });

  it.each(['AppendTaskProperty', 'CreateTask', 'SaveEmailDraft'])(
    'does not retry %s contention',
    (operationName) => {
      expect(
        shouldRetryGraphqlMutation(busy, {
          uuid: operationName,
          transactionId: '92',
          operationName,
        })
      ).toBe(false);
    }
  );

  it.each([
    { code: 'DEPENDENCY_BUSY' },
    { code: 'TASK_BLOCKED', retryable: true },
    { code: 'INTERNAL', retryable: true },
  ])('requires the contention code and retry permission: %s', (extensions) => {
    const error = new CombinedError({
      graphQLErrors: [{ message: 'failed', extensions }],
    });
    expect(
      shouldRetryGraphqlMutation(error, {
        uuid: 'task-not-busy',
        transactionId: '93',
        operationName: 'SetTaskProperty',
      })
    ).toBe(false);
  });

  it('does not retry a mixed rejection', () => {
    const error = new CombinedError({
      graphQLErrors: [
        {
          message: 'retry',
          extensions: { code: 'DEPENDENCY_BUSY', retryable: true },
        },
        { message: 'blocked', extensions: { code: 'TASK_BLOCKED' } },
      ],
    });
    expect(
      shouldRetryGraphqlMutation(error, {
        uuid: 'task-mixed',
        transactionId: '94',
        operationName: 'SetTaskProperty',
      })
    ).toBe(false);
  });
});

it.each([
  'mutation SetTaskProperty($input: SetEntityPropertyInput!) { alias: setTaskProperty(input: $input) { property { id } } }',
  'mutation SetTaskProperty($input: SetEntityPropertyInput!) { setTaskProperty(input: $input) @skip(if: true) { property { id } } }',
  'mutation SetTaskProperty($input: SetEntityPropertyInput!, $other: SetEntityPropertyInput!) { setTaskProperty(input: $other) { property { id } } }',
  'mutation SetTaskProperty($input: SetEntityPropertyInput!) { setTaskProperty(input: $input) { property { id } } otherWrite }',
])('does not retarget a noncanonical task command: %s', async (query) => {
  let sends = 0;
  const result = await retryLegacyTaskStatus(
    {
      body: JSON.stringify({
        query,
        variables: {
          input: {
            propertyDefinitionId: '00000001-0000-0000-0000-000000000002',
          },
        },
      }),
    },
    Response.json({
      errors: [
        { message: 'Unknown field "setTaskProperty" on type "MutationRoot".' },
      ],
    }),
    async () => {
      sends += 1;
      return Response.json({
        data: { setEntityProperty: { id: 'wrong-command' } },
      });
    }
  );
  expect(result).toBeUndefined();
  expect(sends).toBe(0);
});
