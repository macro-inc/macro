import { afterEach, expect, test } from 'bun:test';
import { AgentSession } from '../src/entities/agent-sessions/agent-session';
import { Chat } from '../src/entities/chats/chat';
import { Document } from '../src/entities/documents/document';
import { EmailThread } from '../src/entities/email/thread';
import { Routine, RoutineRun } from '../src/entities/routines/routine';
import { User } from '../src/entities/users/user';
import { Macro, type StructuredCompletionResponse } from '../src/macro';
import { MacroApiError, MacroError } from '../src/utils';

const originalFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = originalFetch;
});

const macro = () =>
  new Macro({
    token: 'user-token',
    hosts: { cognition: 'https://cognition.example.test' },
  });

test('shared AI endpoints preserve request, auth and complete result contracts', async () => {
  const requests: Request[] = [];
  const completion: StructuredCompletionResponse = {
    outcome: { status: 'interrupted', reason: 'provider unavailable' },
    toolActivity: [
      {
        name: 'AddColumn',
        outcome: { status: 'succeeded', changes: { kind: 'schema' } },
      },
    ],
  };
  globalThis.fetch = (async (input) => {
    const request = input instanceof Request ? input : new Request(input);
    requests.push(request);
    return Response.json(
      request.url.endsWith('/decisions')
        ? { probabilities: { urgent: 0.7 } }
        : completion,
    );
  }) as typeof fetch;
  const request = {
    prompt: 'Summarize supplied facts',
    model: 'google/test-model',
    output_schema: { name: 'Summary', schema: { type: 'object' } },
    toolset: { type: 'none' as const },
  };
  await expect(macro().ai.structuredCompletion(request)).resolves.toEqual(
    completion,
  );
  const decision = {
    input: { subject: 'Invoice due tomorrow' },
    questions: { urgent: 'Is there a deadline?' },
  };
  await expect(macro().ai.decide(decision)).resolves.toEqual({
    probabilities: { urgent: 0.7 },
  });
  expect(requests.map((r) => [r.method, r.url])).toEqual([
    ['POST', 'https://cognition.example.test/structured-completion'],
    ['POST', 'https://cognition.example.test/decisions'],
  ]);
  expect(await requests[0].json()).toEqual(request);
  expect(await requests[1].json()).toEqual(decision);
  expect(
    requests.every(
      (r) => r.headers.get('authorization') === 'Bearer user-token',
    ),
  ).toBe(true);
});

const manyQuestions = (count: number) =>
  Object.fromEntries(
    Array.from({ length: count }, (_, i) => [`q${i}`, `Is item ${i} due?`]),
  );

test('decide asks more than 32 questions through the batch endpoint', async () => {
  const requests: Request[] = [];
  const questions = manyQuestions(40);
  const probabilities = Object.fromEntries(
    Object.keys(questions).map((key) => [key, 0.5]),
  );
  globalThis.fetch = (async (input) => {
    const request = input instanceof Request ? input : new Request(input);
    requests.push(request);
    return request.url.endsWith('/decisions/batch')
      ? Response.json({ probabilities, unanswered: [] })
      : Response.json(
          { error: 'ask between 1 and 32 yes/no questions' },
          { status: 400 },
        );
  }) as typeof fetch;
  const request = { input: { subject: 'Invoices' }, questions };
  await expect(macro().ai.decide(request)).resolves.toEqual({
    probabilities,
  });
  expect(requests.map((r) => r.url)).toEqual([
    'https://cognition.example.test/decisions/batch',
  ]);
  expect(await requests[0].json()).toEqual(request);
});

test('decide throws naming the questions a batch left unanswered', async () => {
  globalThis.fetch = (async (_input) =>
    Response.json({
      probabilities: { q0: 0.9 },
      unanswered: ['q1', 'q2'],
    })) as typeof fetch;
  const error = await macro()
    .ai.decide({ input: 'hello', questions: manyQuestions(33) })
    .catch((error: unknown) => error);
  expect(error).toBeInstanceOf(MacroError);
  expect((error as MacroError).message).toContain('q1, q2');
});

test('AI allowance and unavailable responses remain explicit API errors', async () => {
  for (const status of [402, 503]) {
    globalThis.fetch = (async (_input) =>
      Response.json(
        { error: 'unavailable', code: 'test' },
        { status },
      )) as typeof fetch;
    const error = await macro()
      .ai.decide({
        input: 'hello',
        questions: { greeting: 'Is this a greeting?' },
      })
      .catch((error: unknown) => error);
    expect(error).toBeInstanceOf(MacroApiError);
    expect((error as MacroApiError).status).toBe(status);
  }
});

test('ai.ledger auto-paginates, forwards query options, and stops at maxItems', async () => {
  const seenUrls: URL[] = [];
  globalThis.fetch = (async (input) => {
    const request = input instanceof Request ? input : new Request(input);
    const url = new URL(request.url);
    seenUrls.push(url);
    const cursor = url.searchParams.get('cursor');

    if (!cursor) {
      return Response.json({
        entries: [
          {
            id: 'row-1',
            created_at: '2026-12-01T12:00:00Z',
            feature: 'chat',
            model: 'claude-opus-5',
            input_tokens: 100,
            output_tokens: 50,
            cache_read_input_tokens: 0,
            cache_write_input_tokens: 0,
            audio_seconds: null,
            provider_credits: null,
            price: null,
            count_usage: true,
            paid_by_agent_api_key: false,
            entity_id: null,
            entity_type: null,
            agent_session_id: null,
            agent_user_id: null,
            routine_id: null,
            routine_root_id: null,
            routine_run_id: null,
            routine_step: null,
          },
          {
            id: 'row-2',
            created_at: '2026-12-01T11:00:00Z',
            feature: 'chat',
            model: 'claude-opus-5',
            input_tokens: 200,
            output_tokens: 80,
            cache_read_input_tokens: 0,
            cache_write_input_tokens: 0,
            audio_seconds: null,
            provider_credits: null,
            price: null,
            count_usage: true,
            paid_by_agent_api_key: false,
            entity_id: null,
            entity_type: null,
            agent_session_id: null,
            agent_user_id: null,
            routine_id: null,
            routine_root_id: null,
            routine_run_id: null,
            routine_step: null,
          },
        ],
        next_cursor: 'cursor-page-2',
      });
    }

    return Response.json({
      entries: [
        {
          id: 'row-3',
          created_at: '2026-12-01T10:00:00Z',
          feature: 'chat',
          model: 'claude-opus-5',
          input_tokens: 300,
          output_tokens: 90,
          cache_read_input_tokens: 0,
          cache_write_input_tokens: 0,
          audio_seconds: null,
          provider_credits: null,
          price: null,
          count_usage: true,
          paid_by_agent_api_key: false,
          entity_id: null,
          entity_type: null,
          agent_session_id: null,
          agent_user_id: null,
          routine_id: null,
          routine_root_id: null,
          routine_run_id: null,
          routine_step: null,
        },
        {
          id: 'row-4',
          created_at: '2026-12-01T09:00:00Z',
          feature: 'chat',
          model: 'claude-opus-5',
          input_tokens: 400,
          output_tokens: 100,
          cache_read_input_tokens: 0,
          cache_write_input_tokens: 0,
          audio_seconds: null,
          provider_credits: null,
          price: null,
          count_usage: true,
          paid_by_agent_api_key: false,
          entity_id: null,
          entity_type: null,
          agent_session_id: null,
          agent_user_id: null,
          routine_id: null,
          routine_root_id: null,
          routine_run_id: null,
          routine_step: null,
        },
      ],
      next_cursor: null,
    });
  }) as typeof fetch;

  const client = macro();
  const session = client.agentSessions.byId('session-123');
  const from = new Date('2026-12-01T00:00:00.000Z');
  const until = '2026-12-02T00:00:00Z';

  const entries = await Array.fromAsync(
    client.ai.ledger({
      from,
      until,
      agentSession: session,
      countedOnly: true,
      pageSize: 2,
      maxItems: 3,
    }),
  );

  expect(entries.map((entry) => entry.id)).toEqual(['row-1', 'row-2', 'row-3']);
  expect(seenUrls).toHaveLength(2);
  expect(seenUrls[0].pathname).toBe('/ai-usage/ledger');
  expect(seenUrls[0].searchParams.get('from')).toBe('2026-12-01T00:00:00.000Z');
  expect(seenUrls[0].searchParams.get('until')).toBe('2026-12-02T00:00:00Z');
  expect(seenUrls[0].searchParams.get('agent_session_id')).toBe('session-123');
  expect(seenUrls[0].searchParams.get('counted_only')).toBe('true');
  expect(seenUrls[0].searchParams.get('limit')).toBe('2');
  expect(seenUrls[0].searchParams.get('cursor')).toBeNull();
  expect(seenUrls[1].searchParams.get('cursor')).toBe('cursor-page-2');
});

test('ai.ledger hydrates attribution handles and token pricing', async () => {
  globalThis.fetch = (async (_input) =>
    Response.json({
      entries: [
        {
          id: 'doc-row',
          created_at: '2026-12-01T12:00:00Z',
          feature: 'ai_editing',
          model: 'claude-opus-5',
          input_tokens: 2000,
          output_tokens: 1000,
          cache_read_input_tokens: 40000,
          cache_write_input_tokens: 5000,
          audio_seconds: null,
          provider_credits: null,
          price: {
            price_per_million_in: 5.0,
            price_per_million_out: 25.0,
            price_per_million_cache_read: 0.5,
            price_per_million_cache_write: 6.25,
            price_per_audio_minute: null,
            price_per_provider_credit: null,
            total: 0.08625,
          },
          count_usage: true,
          paid_by_agent_api_key: false,
          entity_id: 'doc-1',
          entity_type: 'document',
          agent_session_id: 'sess-1',
          agent_user_id: 'macro|helper@example.com',
          routine_id: 'rout-1',
          routine_root_id: 'rout-root',
          routine_run_id: 'run-1',
          routine_step: 2,
        },
        {
          id: 'unpriced-row',
          created_at: '2026-12-01T11:59:00Z',
          feature: 'chat',
          model: 'claude-opus-5',
          input_tokens: 10,
          output_tokens: 5,
          cache_read_input_tokens: 0,
          cache_write_input_tokens: 0,
          audio_seconds: null,
          provider_credits: null,
          price: null,
          count_usage: false,
          paid_by_agent_api_key: true,
          entity_id: 'chat-1',
          entity_type: 'chat',
          agent_session_id: null,
          agent_user_id: null,
          routine_id: null,
          routine_root_id: null,
          routine_run_id: null,
          routine_step: null,
        },
      ],
      next_cursor: null,
    })) as typeof fetch;

  const [docRow, unpricedRow] = await Array.fromAsync(macro().ai.ledger());

  expect(docRow.createdAt).toBe('2026-12-01T12:00:00Z');
  expect(docRow.inputTokens).toBe(2000);
  expect(docRow.outputTokens).toBe(1000);
  expect(docRow.cacheReadInputTokens).toBe(40000);
  expect(docRow.cacheWriteInputTokens).toBe(5000);
  expect(docRow.audioSeconds).toBeUndefined();
  expect(docRow.providerCredits).toBeUndefined();
  expect(docRow.costUsd).toBe(0.08625);
  expect(docRow.price).toEqual({
    pricePerMillionIn: 5.0,
    pricePerMillionOut: 25.0,
    pricePerMillionCacheRead: 0.5,
    pricePerMillionCacheWrite: 6.25,
    pricePerAudioMinute: undefined,
    pricePerProviderCredit: undefined,
    total: 0.08625,
  });
  expect(docRow.counted).toBe(true);
  expect(docRow.paidByAgentApiKey).toBe(false);
  expect(docRow.entity?.type).toBe('document');
  expect(docRow.entity?.entity).toBeInstanceOf(Document);
  expect(docRow.entity?.entity.id).toBe('doc-1');
  expect(docRow.agentSession).toBeInstanceOf(AgentSession);
  expect(docRow.agentSession?.id).toBe('sess-1');
  expect(docRow.agent).toBeInstanceOf(User);
  expect(docRow.agent?.id).toBe('macro|helper@example.com');
  expect(docRow.routine).toBeInstanceOf(Routine);
  expect(docRow.routine?.id).toBe('rout-1');
  expect(docRow.routineRoot).toBeInstanceOf(Routine);
  expect(docRow.routineRoot?.id).toBe('rout-root');
  expect(docRow.routineRun).toBeInstanceOf(RoutineRun);
  expect(docRow.routineRun?.id).toBe('run-1');
  expect(docRow.routineStep).toBe(2);

  expect(unpricedRow.price).toBeUndefined();
  expect(unpricedRow.costUsd).toBeUndefined();
  expect(unpricedRow.counted).toBe(false);
  expect(unpricedRow.paidByAgentApiKey).toBe(true);
  expect(unpricedRow.entity?.type).toBe('chat');
  expect(unpricedRow.entity?.entity).toBeInstanceOf(Chat);
  expect(unpricedRow.entity?.entity.id).toBe('chat-1');
});

test('ai.ledger hydrates audio, credit, entity types, and null entity_type', async () => {
  globalThis.fetch = (async (_input) =>
    Response.json({
      entries: [
        {
          id: 'email-row',
          created_at: '2026-12-01T11:58:00Z',
          feature: 'email_focus',
          model: 'whisper-1',
          input_tokens: 0,
          output_tokens: 0,
          cache_read_input_tokens: 0,
          cache_write_input_tokens: 0,
          audio_seconds: 90.5,
          provider_credits: null,
          price: {
            price_per_million_in: 0,
            price_per_million_out: 0,
            price_per_million_cache_read: null,
            price_per_million_cache_write: null,
            price_per_audio_minute: 0.006,
            price_per_provider_credit: null,
            total: 0.00905,
          },
          count_usage: false,
          paid_by_agent_api_key: false,
          entity_id: 'thread-1',
          entity_type: 'email_thread',
          agent_session_id: null,
          agent_user_id: null,
          routine_id: null,
          routine_root_id: null,
          routine_run_id: null,
          routine_step: null,
        },
        {
          id: 'session-row',
          created_at: '2026-12-01T11:57:00Z',
          feature: 'agent_activity_summary',
          model: 'tavily',
          input_tokens: 0,
          output_tokens: 0,
          cache_read_input_tokens: 0,
          cache_write_input_tokens: 0,
          audio_seconds: null,
          provider_credits: 3,
          price: {
            price_per_million_in: 0,
            price_per_million_out: 0,
            price_per_million_cache_read: null,
            price_per_million_cache_write: null,
            price_per_audio_minute: null,
            price_per_provider_credit: 0.008,
            total: 0.024,
          },
          count_usage: false,
          paid_by_agent_api_key: false,
          entity_id: 'sess-2',
          entity_type: 'agent_session',
          agent_session_id: 'sess-2',
          agent_user_id: null,
          routine_id: null,
          routine_root_id: null,
          routine_run_id: null,
          routine_step: null,
        },
        {
          id: 'routine-row',
          created_at: '2026-12-01T11:56:00Z',
          feature: 'routine_condition',
          model: 'claude-opus-5',
          input_tokens: 50,
          output_tokens: 10,
          cache_read_input_tokens: 0,
          cache_write_input_tokens: 0,
          audio_seconds: null,
          provider_credits: null,
          price: null,
          count_usage: true,
          paid_by_agent_api_key: false,
          entity_id: 'rout-2',
          entity_type: 'scheduled_action',
          agent_session_id: null,
          agent_user_id: null,
          routine_id: null,
          routine_root_id: null,
          routine_run_id: null,
          routine_step: null,
        },
        {
          id: 'ambiguous-row',
          created_at: '2026-12-01T11:55:00Z',
          feature: 'web_search',
          model: 'tavily',
          input_tokens: 0,
          output_tokens: 0,
          cache_read_input_tokens: 0,
          cache_write_input_tokens: 0,
          audio_seconds: null,
          provider_credits: 1,
          price: null,
          count_usage: false,
          paid_by_agent_api_key: false,
          entity_id: 'unknown-entity-1',
          entity_type: null,
          agent_session_id: null,
          agent_user_id: null,
          routine_id: null,
          routine_root_id: null,
          routine_run_id: null,
          routine_step: null,
        },
      ],
      next_cursor: null,
    })) as typeof fetch;

  const [emailRow, sessionRow, routineRow, ambiguousRow] =
    await Array.fromAsync(macro().ai.ledger());

  expect(emailRow.audioSeconds).toBe(90.5);
  expect(emailRow.price?.pricePerAudioMinute).toBe(0.006);
  expect(emailRow.entity?.type).toBe('email_thread');
  expect(emailRow.entity?.entity).toBeInstanceOf(EmailThread);
  expect(emailRow.entity?.entity.id).toBe('thread-1');

  expect(sessionRow.providerCredits).toBe(3);
  expect(sessionRow.price?.pricePerProviderCredit).toBe(0.008);
  expect(sessionRow.entity?.type).toBe('agent_session');
  expect(sessionRow.entity?.entity).toBeInstanceOf(AgentSession);
  expect(sessionRow.entity?.entity.id).toBe('sess-2');

  expect(routineRow.entity?.type).toBe('scheduled_action');
  expect(routineRow.entity?.entity).toBeInstanceOf(Routine);
  expect(routineRow.entity?.entity.id).toBe('rout-2');

  expect(ambiguousRow.entity).toBeUndefined();
});

test('ai.ledger propagates API errors', async () => {
  globalThis.fetch = (async (_input) =>
    Response.json(
      { message: 'invalid ledger cursor' },
      { status: 400 },
    )) as typeof fetch;

  const error = await Array.fromAsync(macro().ai.ledger()).catch(
    (err: unknown) => err,
  );
  expect(error).toBeInstanceOf(MacroApiError);
  expect((error as MacroApiError).status).toBe(400);
  expect((error as MacroApiError).message).toContain('invalid ledger cursor');
});

test('ai.ledger validates invalid Date, pageSize, and agentSession before fetching', () => {
  let called = false;
  globalThis.fetch = (async (_input) => {
    called = true;
    return Response.json({ entries: [], next_cursor: null });
  }) as typeof fetch;

  const client = macro();

  expect(() => client.ai.ledger({ from: new Date('not-a-date') })).toThrow(
    MacroError,
  );
  expect(() => client.ai.ledger({ until: new Date(Number.NaN) })).toThrow(
    MacroError,
  );

  for (const pageSize of [0, -5, 1.5, 501, Number.NaN]) {
    expect(() => client.ai.ledger({ pageSize })).toThrow(MacroError);
  }

  const untypedLedger = client.ai.ledger.bind(client.ai) as (
    options?: Record<string, unknown>,
  ) => unknown;

  expect(() =>
    untypedLedger({
      // Untyped caller passing a raw string instead of an AgentSession handle.
      agentSession: 'session-123',
    }),
  ).toThrow(MacroError);

  expect(() =>
    untypedLedger({
      agentSession: { id: 'session-123' },
    }),
  ).toThrow(MacroError);

  expect(called).toBe(false);
});

test('ai.ledger preserves valid microsecond RFC 3339 strings and trailing zeros verbatim', async () => {
  const seenUrls: URL[] = [];
  globalThis.fetch = (async (input) => {
    seenUrls.push(
      new URL(typeof input === 'string' ? input : (input as Request).url),
    );
    return Response.json({ entries: [], next_cursor: null });
  }) as typeof fetch;

  const client = macro();

  const fromMicros = '2024-02-29T12:34:56.123456Z';
  const untilTrailingZeros = '2024-02-29T14:34:56.1234570000+02:00';
  await Array.fromAsync(
    client.ai.ledger({ from: fromMicros, until: untilTrailingZeros }),
  );

  expect(seenUrls).toHaveLength(1);
  expect(seenUrls[0].searchParams.get('from')).toBe(fromMicros);
  expect(seenUrls[0].searchParams.get('until')).toBe(untilTrailingZeros);

  // Offset-adjusted boundary instants inside 1970..=9999 UTC are accepted verbatim.
  const minBoundary = '1969-12-31T23:00:00.000000-01:00';
  const maxBoundary = '9999-12-31T23:59:59.999999Z';
  await Array.fromAsync(
    client.ai.ledger({ from: minBoundary, until: maxBoundary }),
  );
  expect(seenUrls[1].searchParams.get('from')).toBe(minBoundary);
  expect(seenUrls[1].searchParams.get('until')).toBe(maxBoundary);
});

test('ai.ledger rejects invalid RFC 3339 strings, calendar dates, leap seconds, and sub-microsecond precision synchronously', () => {
  let called = false;
  globalThis.fetch = (async (_input) => {
    called = true;
    return Response.json({ entries: [], next_cursor: null });
  }) as typeof fetch;

  const client = macro();

  const invalidTimestamps = [
    '',
    'not-a-timestamp',
    '2026-01-01',
    '2026-01-01T00:00:00',
    '2026-01-01 00:00:00Z',
    '2026-01-01T00:00:00.Z',
    '2026-01-01T00:00:00+0200',
    '2026-01-01T24:00:00Z',
    '2026-01-01T00:60:00Z',
    '2026-01-01T00:00:00+24:00',
    '2026-01-01T00:00:00+00:60',
    // Real calendar rejections
    '2026-02-30T00:00:00Z',
    '2026-02-29T00:00:00Z',
    '1900-02-29T00:00:00Z',
    '2026-04-31T00:00:00Z',
    '2026-13-01T00:00:00Z',
    '2026-00-01T00:00:00Z',
    '2026-01-00T00:00:00Z',
    // Leap seconds
    '2026-12-31T23:59:60Z',
    '2016-12-31T23:59:60.000000Z',
    // Non-zero sub-microsecond digits
    '2026-01-01T00:00:00.1234567Z',
    '2026-01-01T00:00:00.1234560001Z',
    '2026-01-01T00:00:00.0000001+02:00',
    // Out of 1970..=9999 UTC range
    '1969-12-31T23:59:59.999999Z',
    '1970-01-01T00:00:00+01:00',
    '9999-12-31T23:59:59.999999-01:00',
  ];

  for (const ts of invalidTimestamps) {
    expect(() => client.ai.ledger({ from: ts })).toThrow(MacroError);
    expect(() => client.ai.ledger({ until: ts })).toThrow(MacroError);
  }

  expect(() =>
    client.ai.ledger({ from: new Date('1969-12-31T23:59:59.999Z') }),
  ).toThrow(MacroError);

  expect(called).toBe(false);
});

test('ai.ledger rejects from >= until synchronously across microsecond and offset bounds', () => {
  let called = false;
  globalThis.fetch = (async (_input) => {
    called = true;
    return Response.json({ entries: [], next_cursor: null });
  }) as typeof fetch;

  const client = macro();

  const reversedPairs: Array<[Date | string, Date | string]> = [
    ['2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'],
    ['2026-01-01T02:00:00+02:00', '2026-01-01T00:00:00Z'],
    ['2026-01-01T00:00:00.000002Z', '2026-01-01T00:00:00.000001Z'],
    ['2026-01-01T00:00:00.000001Z', '2026-01-01T00:00:00.000001000Z'],
    [new Date('2026-01-02T00:00:00Z'), new Date('2026-01-01T00:00:00Z')],
    [new Date('2026-01-01T00:00:00.000Z'), '2026-01-01T00:00:00.000000Z'],
  ];

  for (const [from, until] of reversedPairs) {
    expect(() => client.ai.ledger({ from, until })).toThrow(MacroError);
  }

  expect(called).toBe(false);
});
