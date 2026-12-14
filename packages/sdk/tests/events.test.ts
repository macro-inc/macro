import { afterEach, describe, expect, setSystemTime, test } from 'bun:test';
import { createSseClient } from '../generated/storage/core/serverSentEvents.gen';
import { EventStreamRevokedError, Macro } from '../src/macro';
import { MacroError } from '../src/utils';

const originalFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = originalFetch;
  setSystemTime();
});

const created = {
  event_type: 'document.created' as const,
  metadata: {
    document_id: 'doc_1',
    document_name: 'Notes',
    owner: 'macro|owner@example.com',
  },
};

function sseBody(event: unknown): string {
  return `event: ${typeof event === 'object' && event && 'event_type' in event ? event.event_type : 'message'}\ndata: ${JSON.stringify(event)}\n\n`;
}

async function sign(
  secret: string,
  timestamp: string,
  rawBody: string,
): Promise<string> {
  const enc = new TextEncoder();
  const key = await crypto.subtle.importKey(
    'raw',
    enc.encode(secret),
    { name: 'HMAC', hash: 'SHA-256' },
    false,
    ['sign'],
  );
  const digest = await crypto.subtle.sign(
    'HMAC',
    key,
    enc.encode(`${timestamp}.${rawBody}`),
  );
  return `v1=${new Uint8Array(digest).toHex()}`;
}

describe('MacroEvents', () => {
  test('is always available and defaults listen() filters from .on()', async () => {
    let request: Request | undefined;
    const delivered = Promise.withResolvers<typeof created>();
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return new Response(sseBody(created), {
        status: 200,
        headers: { 'content-type': 'text/event-stream' },
      });
    }) as typeof fetch;

    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    expect(macro.events).toBeDefined();

    macro.events.on('document.created', (event) => {
      delivered.resolve({
        event_type: event.event_type,
        metadata: event.metadata,
      });
    });
    const stop = await macro.events.listen();
    const event = await delivered.promise;
    stop();

    expect(event).toEqual(created);
    expect(request?.method).toBe('GET');
    expect(request?.headers.get('authorization')).toBe('Bearer user-token');
    const url = new URL(request?.url ?? '');
    expect(url.origin + url.pathname).toBe(
      'https://storage.example.test/events/stream',
    );
    expect(url.searchParams.get('scope')).toBe('user');
    expect(url.searchParams.get('resume')).toBeNull();
    expect(JSON.parse(url.searchParams.get('filters') ?? '[]')).toEqual([
      { events: ['document.created'] },
    ]);
  });

  test("listen() hands on the publisher's traceparent when the server sends one", async () => {
    const traceparent = `00-${'1'.repeat(32)}-${'2'.repeat(16)}-01`;
    const delivered: (string | undefined)[] = [];
    const both = Promise.withResolvers<void>();
    globalThis.fetch = (async (_input) =>
      new Response(
        `${sseBody({ ...created, traceparent })}${sseBody(created)}`,
        { status: 200, headers: { 'content-type': 'text/event-stream' } },
      )) as typeof fetch;

    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    macro.events.on('document.created', (event) => {
      delivered.push(event.traceparent);
      if (delivered.length === 2) both.resolve();
    });
    const stop = await macro.events.listen();
    await both.promise;
    stop();

    // An older server sends the envelope alone.
    expect(delivered).toEqual([traceparent, undefined]);
  });

  test('listen() skips the stream heartbeats a newer server sends', async () => {
    const delivered = Promise.withResolvers<string>();
    const errors: unknown[] = [];
    const onError = (error: unknown) => errors.push(error);
    process.on('unhandledRejection', onError);
    globalThis.fetch = (async (_input) =>
      new Response(`event: heartbeat\ndata: {}\n\n${sseBody(created)}`, {
        status: 200,
        headers: { 'content-type': 'text/event-stream' },
      })) as typeof fetch;

    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    macro.events.on('document.created', (event) => {
      delivered.resolve(event.event_type);
    });
    const stop = await macro.events.listen();
    const eventType = await delivered.promise;
    stop();
    process.off('unhandledRejection', onError);

    expect(eventType).toBe('document.created');
    expect(errors).toEqual([]);
  });

  test('listen() sends explicit filters and scope', async () => {
    const seen = Promise.withResolvers<Request>();
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      seen.resolve(request);
      return new Response('', {
        status: 200,
        headers: { 'content-type': 'text/event-stream' },
      });
    }) as typeof fetch;

    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const stop = await macro.events.listen({
      filters: [{ events: ['message.posted'], ids: ['chan_1'] }],
      scope: 'team',
    });
    const request = await seen.promise;
    stop();

    const url = new URL(request.url);
    expect(url.searchParams.get('scope')).toBe('team');
    expect(JSON.parse(url.searchParams.get('filters') ?? '[]')).toEqual([
      { events: ['message.posted'], ids: ['chan_1'] },
    ]);
  });

  test('stopping a live stream is quiet: no unhandled rejection from the abort', async () => {
    // A stream that stays open, as Macro's does between events.
    const server = Bun.serve({
      port: 0,
      fetch: () =>
        new Response(
          new ReadableStream({
            start(controller) {
              controller.enqueue(new TextEncoder().encode(sseBody(created)));
            },
          }),
          { headers: { 'content-type': 'text/event-stream' } },
        ),
    });
    const unhandled: unknown[] = [];
    const record = (reason: unknown) => unhandled.push(reason);
    process.on('unhandledRejection', record);
    try {
      const macro = new Macro({
        token: 'user-token',
        hosts: { storage: `http://localhost:${server.port}` },
      });
      const delivered = Promise.withResolvers<void>();
      macro.events.on('document.created', () => delivered.resolve());
      const errors: unknown[] = [];
      const stop = await macro.events.listen({
        onError: (error) => errors.push(error),
      });
      await delivered.promise;
      // Idle, as a stream is between events when its listener stops it.
      await Bun.sleep(20);

      stop();
      await Bun.sleep(100);

      expect(unhandled).toEqual([]);
      expect(errors).toEqual([]);
    } finally {
      process.off('unhandledRejection', record);
      await server.stop(true);
    }
  });

  const createdFor = (id: string) => ({
    event_type: 'document.created' as const,
    metadata: {
      document_id: id,
      document_name: id,
      owner: 'macro|o@example.com',
    },
  });
  const eventStream = (body: string, close: boolean) =>
    new Response(
      new ReadableStream({
        start(controller) {
          if (body) controller.enqueue(new TextEncoder().encode(body));
          if (close) controller.close();
        },
      }),
      { headers: { 'content-type': 'text/event-stream' } },
    );

  /** Answers each request with the next response and records the requests. */
  const respondInOrder = (responses: Response[]): Request[] => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      if (new URL(request.url).pathname !== '/events/stream')
        return new Response(null, { status: 404 });
      requests.push(request);
      return responses.shift() ?? eventStream('', false);
    }) as typeof fetch;
    return requests;
  };

  test('a stream the server closes (a restart) is reopened, and events after it still arrive', async () => {
    // The first connection delivers one event and ends, as a server that is
    // shutting down does; the next one delivers the event sent after it.
    const requests = respondInOrder([
      eventStream(`: open\n\n${sseBody(createdFor('before'))}`, true),
      eventStream(`: open\n\n${sseBody(createdFor('after'))}`, false),
    ]);
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const seen: string[] = [];
    const after = Promise.withResolvers<void>();
    macro.events.on('document.created', (event) => {
      seen.push(event.metadata.document_id);
      if (event.metadata.document_id === 'after') after.resolve();
    });
    const drops: Date[] = [];
    const opens: Date[] = [];
    const stop = await macro.events.listen({
      onDrop: (at) => drops.push(at),
      onOpen: (at) => opens.push(at),
    });

    await after.promise;
    stop();

    expect(seen).toEqual(['before', 'after']);
    expect(requests).toHaveLength(2);
    // Told of the drop once, and of each open (the first and the reopen),
    // so a caller can resync what the gap may have missed once events reach
    // it again.
    expect(drops).toHaveLength(1);
    expect(opens).toHaveLength(2);
    const [, reopened] = opens;
    const [dropped] = drops;
    expect(reopened && dropped && reopened >= dropped).toBe(true);
  });

  test('a drop is told once, however many reconnects fail before the stream is back', async () => {
    const requests = respondInOrder([
      eventStream(sseBody(createdFor('before')), true),
      new Response('down', { status: 503 }),
      eventStream(sseBody(createdFor('after')), false),
    ]);
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const after = Promise.withResolvers<void>();
    macro.events.on('document.created', (event) => {
      if (event.metadata.document_id === 'after') after.resolve();
    });
    const drops: Date[] = [];
    const opens: Date[] = [];
    const stop = await macro.events.listen({
      onDrop: (at) => drops.push(at),
      onOpen: (at) => opens.push(at),
    });
    await after.promise;
    stop();

    expect(requests).toHaveLength(3);
    expect(drops).toHaveLength(1);
    expect(opens).toHaveLength(2);
  }, 10_000);

  test('a resumed stream asks for the events after its last id on every connect, and says which it handled', async () => {
    // The first connection carries e1, a heartbeat (no id) and ends; the
    // second carries e2 and stays open.
    const requests = respondInOrder([
      eventStream(
        `: open\n\nid: e1\n${sseBody(createdFor('d1'))}event: heartbeat\ndata: {}\n\n`,
        true,
      ),
      eventStream(`id: e2\n${sseBody(createdFor('d2'))}`, false),
    ]);
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const handled: string[] = [];
    const second = Promise.withResolvers<void>();
    macro.events.on('document.created', (event) => {
      handled.push(`handler ${event.metadata.document_id}`);
    });
    const stop = await macro.events.listen({
      resume: { lastEventId: 'e0' },
      onEventId: (id) => {
        handled.push(`id ${id}`);
        if (id === 'e2') second.resolve();
      },
    });
    await second.promise;
    stop();

    expect(requests).toHaveLength(2);
    const [first, reconnect] = requests;
    expect(new URL(first?.url ?? '').searchParams.get('resume')).toBe('true');
    expect(first?.headers.get('last-event-id')).toBe('e0');
    // The heartbeat after e1 moves nothing: the reconnect resumes after e1.
    expect(new URL(reconnect?.url ?? '').searchParams.get('resume')).toBe(
      'true',
    );
    expect(reconnect?.headers.get('last-event-id')).toBe('e1');
    // Each id is reported once its event was handled; the heartbeat is
    // never dispatched or reported.
    expect(handled).toEqual(['handler d1', 'id e1', 'handler d2', 'id e2']);
  });

  test('empty streams back off progressively without receiving an event', async () => {
    const controller = new AbortController();
    const delays: number[] = [];
    const values: unknown[] = [];
    respondInOrder([
      eventStream('', true),
      eventStream('', true),
      eventStream('', true),
    ]);
    const { stream } = createSseClient({
      url: 'https://storage.example.test/events/stream',
      signal: controller.signal,
      sseDefaultRetryDelay: 1,
      sseSleepFn: async (delay) => {
        delays.push(delay);
        if (delays.length === 3) controller.abort();
      },
    });
    for await (const value of stream) values.push(value);
    expect(values).toEqual([]);
    expect(delays).toEqual([1, 2, 4]);
  });

  test('a handler that throws is reported, its id still counts, and the stream goes on', async () => {
    respondInOrder([
      eventStream(
        `id: e1\n${sseBody(createdFor('bad'))}id: e2\n${sseBody(createdFor('good'))}`,
        false,
      ),
    ]);
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const handled: string[] = [];
    const good = Promise.withResolvers<void>();
    macro.events.on('document.created', (event) => {
      if (event.metadata.document_id === 'bad')
        throw new Error('handler broke');
      handled.push(event.metadata.document_id);
    });
    const handlerErrors: unknown[] = [];
    const errors: unknown[] = [];
    const ids: string[] = [];
    const stop = await macro.events.listen({
      onHandlerError: (error) => handlerErrors.push(error),
      onError: (error) => errors.push(error),
      onEventId: (id) => {
        ids.push(id);
        if (id === 'e2') good.resolve();
      },
    });
    await good.promise;
    stop();

    expect(handlerErrors).toEqual([new Error('handler broke')]);
    expect(errors).toEqual([]);
    expect(handled).toEqual(['good']);
    // The failed event's id counts too, so it is never replayed forever.
    expect(ids).toEqual(['e1', 'e2']);
  });

  test('listen() without resume replays after its last event on a reconnect', async () => {
    const requests: Request[] = [];
    const bodies = [
      `id: e1\nevent: document.created\ndata: ${JSON.stringify({ ...created, event_id: 'e1' })}\n\n`,
      // The replay repeats e1, which the stream drops.
      `id: e1\nevent: document.created\ndata: ${JSON.stringify({ ...created, event_id: 'e1' })}\n\n` +
        `id: e2\nevent: document.created\ndata: ${JSON.stringify({ ...created, event_id: 'e2' })}\n\n`,
    ];
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      return new Response(bodies.shift() ?? '', {
        status: 200,
        headers: { 'content-type': 'text/event-stream' },
      });
    }) as typeof fetch;

    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    const seen: string[] = [];
    const twice = Promise.withResolvers<void>();
    macro.events.on('document.created', (event) => {
      seen.push(event.document.id);
      if (seen.length === 2) twice.resolve();
    });
    const stop = await macro.events.listen();
    await twice.promise;
    stop();

    expect(seen).toEqual(['doc_1', 'doc_1']);
    expect(requests).toHaveLength(2);
    expect(
      new URL(requests[0]?.url ?? '').searchParams.get('resume'),
    ).toBeNull();
    expect(new URL(requests[1]?.url ?? '').searchParams.get('resume')).toBe(
      'true',
    );
    expect(requests[1]?.headers.get('last-event-id')).toBe('e1');
  });

  test('listen() reconnects with a refreshed token after the credential is revoked', async () => {
    const requests: Request[] = [];
    const bodies = [
      `id: e1\nevent: document.created\ndata: ${JSON.stringify({ ...created, event_id: 'e1' })}\n\n` +
        'event: revoked\ndata: {"type":"revoked","reason":"credential"}\n\n',
      `id: e2\nevent: document.created\ndata: ${JSON.stringify({ ...created, event_id: 'e2' })}\n\n`,
    ];
    globalThis.fetch = (async (input) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      return new Response(bodies.shift() ?? '', {
        status: 200,
        headers: { 'content-type': 'text/event-stream' },
      });
    }) as typeof fetch;

    let issued = 0;
    const macro = new Macro({
      auth: { type: 'user', token: () => `token-${++issued}` },
      hosts: { storage: 'https://storage.example.test' },
    });
    const errors: unknown[] = [];
    const twice = Promise.withResolvers<void>();
    let seen = 0;
    macro.events.on('document.created', () => {
      seen += 1;
      if (seen === 2) twice.resolve();
    });
    const stop = await macro.events.listen({
      onError: (error) => errors.push(error),
    });
    await twice.promise;
    stop();

    expect(errors).toEqual([]);
    expect(requests[0]?.headers.get('authorization')).toBe('Bearer token-1');
    expect(requests[1]?.headers.get('authorization')).toBe('Bearer token-2');
    expect(requests[1]?.headers.get('last-event-id')).toBe('e1');
  });

  test('listen() does not reconnect a deleted bot, even with a token function', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      requests.push(input instanceof Request ? input : new Request(input));
      return new Response(
        'event: revoked\ndata: {"type":"revoked","reason":"bot_deleted"}\n\n',
        { status: 200, headers: { 'content-type': 'text/event-stream' } },
      );
    }) as typeof fetch;

    const macro = new Macro({
      auth: { type: 'user', token: () => 'fresh-token' },
      hosts: { storage: 'https://storage.example.test' },
    });
    macro.events.on('document.created', () => {});
    const reported = Promise.withResolvers<unknown>();
    await macro.events.listen({ onError: reported.resolve });

    const error = await reported.promise;
    expect(error).toBeInstanceOf(EventStreamRevokedError);
    expect((error as EventStreamRevokedError).reason).toBe('bot_deleted');
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(requests).toHaveLength(1);
  });

  test('listen() gives up after 3 short-lived revoked closes in a row with no event', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      requests.push(input instanceof Request ? input : new Request(input));
      return new Response(
        'event: revoked\ndata: {"type":"revoked","reason":"credential"}\n\n',
        { status: 200, headers: { 'content-type': 'text/event-stream' } },
      );
    }) as typeof fetch;

    const macro = new Macro({
      auth: { type: 'user', token: () => 'soon-expiring-token' },
      hosts: { storage: 'https://storage.example.test' },
    });
    macro.events.on('document.created', () => {});
    const reported = Promise.withResolvers<unknown>();
    await macro.events.listen({ onError: reported.resolve });

    const error = await reported.promise;
    expect(error).toBeInstanceOf(EventStreamRevokedError);
    expect((error as EventStreamRevokedError).reason).toBe('credential');
    expect(requests).toHaveLength(3);
  }, 10_000);

  test('listen() keeps reconnecting a quiet stream whose token expires normally', async () => {
    const requests: Request[] = [];
    const fourth = Promise.withResolvers<void>();
    let now = Date.now();
    globalThis.fetch = (async (input) => {
      requests.push(input instanceof Request ? input : new Request(input));
      if (requests.length === 4) fourth.resolve();
      // Each connection stays up for 3 minutes before the token expires.
      now += 180_000;
      setSystemTime(new Date(now));
      return new Response(
        'event: revoked\ndata: {"type":"revoked","reason":"credential"}\n\n',
        { status: 200, headers: { 'content-type': 'text/event-stream' } },
      );
    }) as typeof fetch;

    const macro = new Macro({
      auth: { type: 'user', token: () => 'hourly-token' },
      hosts: { storage: 'https://storage.example.test' },
    });
    macro.events.on('document.created', () => {});
    const errors: unknown[] = [];
    const stop = await macro.events.listen({
      onError: (error) => errors.push(error),
    });
    await fourth.promise;
    stop();

    expect(errors).toEqual([]);
    expect(requests.length).toBeGreaterThanOrEqual(4);
  }, 10_000);

  test('listen() stops and reports a revoked fixed credential', async () => {
    const requests: Request[] = [];
    globalThis.fetch = (async (input) => {
      requests.push(input instanceof Request ? input : new Request(input));
      return new Response(
        'event: revoked\ndata: {"type":"revoked","reason":"credential"}\n\n',
        { status: 200, headers: { 'content-type': 'text/event-stream' } },
      );
    }) as typeof fetch;

    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    macro.events.on('document.created', () => {});
    const reported = Promise.withResolvers<unknown>();
    await macro.events.listen({ onError: reported.resolve });

    expect(await reported.promise).toBeInstanceOf(EventStreamRevokedError);
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(requests).toHaveLength(1);
  });

  test('listen() throws when there are no filters or handlers', async () => {
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    await expect(macro.events.listen()).rejects.toThrow(MacroError);
  });

  test('webhook() requires a signing secret', () => {
    const macro = new Macro({
      token: 'user-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    expect(() => macro.events.webhook()).toThrow(MacroError);
  });

  test('webhook() verifies the signature and dispatches', async () => {
    const rawBody = JSON.stringify(created);
    const timestamp = '1710000000';
    const secret = 'whsec_test';
    const signature = await sign(secret, timestamp, rawBody);
    const received = Promise.withResolvers<string>();

    const macro = new Macro({
      token: 'user-token',
      webhookSecret: secret,
      hosts: { storage: 'https://storage.example.test' },
    });
    macro.events.on('document.created', (event) => {
      received.resolve(event.document.id);
    });

    const response = await macro.events.webhook()(
      new Request('https://example.test/webhook', {
        method: 'POST',
        body: rawBody,
        headers: {
          'x-macro-event': 'document.created',
          'x-macro-timestamp': timestamp,
          'x-macro-signature': signature,
        },
      }),
    );

    expect(response.status).toBe(200);
    await expect(received.promise).resolves.toBe('doc_1');
  });

  test("an agent's credential-change, access-resolved, and request-answered hints reach their handlers; other vault events don't", async () => {
    const secret = 'whsec_test';
    const timestamp = '1710000000';
    const macro = new Macro({
      token: 'agent-token',
      webhookSecret: secret,
      hosts: { storage: 'https://storage.example.test' },
    });
    const changed: string[] = [];
    const resolved: string[] = [];
    const answered: string[] = [];
    let createdCount = 0;
    macro.events.on('passwords.credential_request.answered', (event) => {
      answered.push(
        `${event.team.id}/${event.metadata.requestId}/${event.metadata.status}`,
      );
    });
    macro.events.on('passwords.credential.changed', (event) => {
      changed.push(`${event.team.id}/${event.metadata.itemId}`);
    });
    macro.events.on('passwords.access_request.resolved', (event) => {
      resolved.push(
        `${event.team.id}/${event.metadata.itemId}/${event.metadata.requestId}/${event.metadata.status}`,
      );
    });
    macro.events.on('passwords.credential_request.created', () => {
      createdCount += 1;
    });
    const deliver = async (event: unknown) => {
      const rawBody = JSON.stringify(event);
      return macro.events.webhook()(
        new Request('https://example.test/webhook', {
          method: 'POST',
          body: rawBody,
          headers: {
            'x-macro-timestamp': timestamp,
            'x-macro-signature': await sign(secret, timestamp, rawBody),
          },
        }),
      );
    };

    await deliver({
      event_type: 'passwords.credential.changed',
      metadata: { teamId: 'team-1', itemId: 'item-1' },
    });
    await deliver({
      event_type: 'passwords.access_request.resolved',
      metadata: {
        teamId: 'team-1',
        itemId: 'item-1',
        requestId: 'request-1',
        status: 'approved',
      },
    });
    await deliver({
      event_type: 'passwords.credential_request.created',
      metadata: {
        teamId: 'team-1',
        requestId: 'request-3',
        channelId: 'chan-1',
        need: 'login',
      },
    });
    await deliver({
      event_type: 'passwords.credential_request.answered',
      metadata: {
        teamId: 'team-1',
        requestId: 'request-2',
        status: 'declined',
        itemId: null,
      },
    });

    expect(changed).toEqual(['team-1/item-1']);
    expect(answered).toEqual(['team-1/request-2/declined']);
    expect(resolved).toEqual(['team-1/item-1/request-1/approved']);
    expect(createdCount).toBe(0);
  });

  test('webhook() rejects a bad signature', async () => {
    const macro = new Macro({
      token: 'user-token',
      webhookSecret: 'whsec_test',
      hosts: { storage: 'https://storage.example.test' },
    });

    await expect(
      macro.events.webhook()(
        new Request('https://example.test/webhook', {
          method: 'POST',
          body: JSON.stringify(created),
          headers: {
            'x-macro-timestamp': '1710000000',
            'x-macro-signature': 'v1=deadbeef',
          },
        }),
      ),
    ).rejects.toThrow('invalid webhook signature');
  });

  test('webhook() rejects a well-formed signature off by one digit', async () => {
    const rawBody = JSON.stringify(created);
    const timestamp = '1710000000';
    const valid = await sign('whsec_test', timestamp, rawBody);
    const last = valid.at(-1) === '0' ? '1' : '0';
    const macro = new Macro({
      token: 'user-token',
      webhookSecret: 'whsec_test',
      hosts: { storage: 'https://storage.example.test' },
    });

    for (const signature of [`${valid.slice(0, -1)}${last}`, `${valid}0`]) {
      await expect(
        macro.events.webhook()(
          new Request('https://example.test/webhook', {
            method: 'POST',
            body: rawBody,
            headers: {
              'x-macro-timestamp': timestamp,
              'x-macro-signature': signature,
            },
          }),
        ),
      ).rejects.toThrow('invalid webhook signature');
    }
  });
});
