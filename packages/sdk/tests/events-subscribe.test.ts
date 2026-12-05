import { afterEach, describe, expect, spyOn, test } from 'bun:test';
import { EventStream } from '../src/events/subscribe';
import { Macro } from '../src/macro';
import { MacroError } from '../src/utils';

const originalFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = originalFetch;
});

function created(eventId: string, documentId = 'doc_1') {
  return {
    event_id: eventId,
    schema_version: 1,
    event_type: 'document.created' as const,
    metadata: {
      document_id: documentId,
      document_name: 'Notes',
      owner: 'macro|owner@example.com',
    },
  };
}

/** One SSE frame. */
function frame(event: string, data: unknown, id?: string): string {
  return `${id ? `id: ${id}\n` : ''}event: ${event}\ndata: ${JSON.stringify(data)}\n\n`;
}

/** A connection the fake server answers: frames, then close or hang. */
type Connection = { status: number } | { frames: string[]; hang?: boolean };

/**
 * A fake event stream server: answers each request with the next scripted
 * connection and records the requests.
 */
function fakeServer(connections: Connection[]) {
  const requests: Request[] = [];
  globalThis.fetch = (async (input: Request | string | URL) => {
    const request = input instanceof Request ? input : new Request(input);
    requests.push(request);
    const connection = connections.shift() ?? { frames: [], hang: true };
    if ('status' in connection) {
      return new Response(JSON.stringify({ message: 'refused' }), {
        status: connection.status,
      });
    }
    const encoder = new TextEncoder();
    const body = new ReadableStream<Uint8Array>({
      start(controller) {
        for (const chunk of connection.frames) {
          controller.enqueue(encoder.encode(chunk));
        }
        if (!connection.hang) {
          controller.close();
          return;
        }
        request.signal.addEventListener('abort', () => {
          try {
            controller.error(new DOMException('aborted', 'AbortError'));
          } catch {
            // already closed
          }
        });
      },
    });
    return new Response(body, {
      status: 200,
      headers: { 'content-type': 'text/event-stream' },
    });
  }) as typeof fetch;
  return requests;
}

function macro() {
  return new Macro({
    token: 'user-token',
    hosts: { storage: 'https://storage.example.test' },
  });
}

async function take<T>(stream: AsyncIterable<T>, count: number): Promise<T[]> {
  const items: T[] = [];
  for await (const item of stream) {
    items.push(item);
    if (items.length === count) break;
  }
  return items;
}

describe('macro.events.subscribe', () => {
  test('sends its filters and yields hydrated events with their id as the cursor', async () => {
    const requests = fakeServer([
      { frames: [frame('document.created', created('e1'), 'e1')], hang: true },
    ]);
    const channel = { id: 'chan_1' };

    const stream = macro().events.subscribe({
      events: ['document.*', 'message.posted'],
      ids: [channel],
      entityTypes: ['document'],
      scope: 'team',
    });
    const [event] = await take(stream, 1);

    expect(event?.event_type).toBe('document.created');
    if (event?.event_type !== 'document.created') throw new Error('narrowing');
    expect(event.document.id).toBe('doc_1');
    expect(stream.cursor).toBe('e1');
    expect(stream.closeReason).toBe('closed');

    const url = new URL(requests[0]?.url ?? '');
    expect(url.pathname).toBe('/events/stream');
    expect(url.searchParams.get('scope')).toBe('team');
    expect(url.searchParams.get('resume')).toBeNull();
    expect(requests[0]?.headers.get('last-event-id')).toBeNull();
    expect(JSON.parse(url.searchParams.get('filters') ?? '')).toEqual([
      {
        events: ['document.*', 'message.posted'],
        ids: ['chan_1'],
        entity_types: ['document'],
      },
    ]);
    expect(requests[0]?.headers.get('authorization')).toBe('Bearer user-token');
  });

  test('resumes after a saved event id and drops the repeat of it', async () => {
    const requests = fakeServer([
      {
        frames: [
          frame('document.created', created('e1'), 'e1'),
          frame('document.created', created('e2', 'doc_2'), 'e2'),
        ],
        hang: true,
      },
    ]);

    const stream = macro().events.subscribe({
      events: ['document.created'],
      cursor: 'e1',
    });
    const [event] = await take(stream, 1);

    expect(event?.metadata.document_id).toBe('doc_2');
    const url = new URL(requests[0]?.url ?? '');
    expect(url.searchParams.get('resume')).toBe('true');
    expect(url.searchParams.get('cursor')).toBeNull();
    expect(requests[0]?.headers.get('last-event-id')).toBe('e1');
  });

  test('skips heartbeats and hands on the trace beside the envelope', async () => {
    const traceparent = `00-${'1'.repeat(32)}-${'2'.repeat(16)}-01`;
    fakeServer([
      {
        frames: [
          ': open\n\n',
          frame('document.created', { ...created('e1'), traceparent }, 'e1'),
          'event: heartbeat\ndata: {}\n\n',
          frame('document.created', created('e2', 'doc_2'), 'e2'),
          'event: heartbeat\ndata: {}\n\n',
        ],
        hang: true,
      },
    ]);

    const stream = macro().events.subscribe({ events: ['document.created'] });
    const events = await take(stream, 2);

    expect(
      events.map((event) => [event.metadata.document_id, event.traceparent]),
    ).toEqual([
      ['doc_1', traceparent],
      ['doc_2', undefined],
    ]);
    // A heartbeat has no id: the cursor stays on the last event.
    expect(stream.cursor).toBe('e2');
  });

  test('resumes after its last event when the server closes and drops repeats', async () => {
    const requests = fakeServer([
      {
        frames: [
          frame('document.created', created('e1'), 'e1'),
          frame('document.created', created('e2', 'doc_2'), 'e2'),
        ],
      },
      {
        frames: [
          // The replay starts shortly before e2's mint time.
          frame('document.created', created('e1'), 'e1'),
          frame('document.created', created('e3', 'doc_3'), 'e3'),
        ],
        hang: true,
      },
    ]);

    const stream = macro().events.subscribe({ events: ['document.created'] });
    const events = await take(stream, 3);

    expect(events.map((event) => event.metadata.document_id)).toEqual([
      'doc_1',
      'doc_2',
      'doc_3',
    ]);
    expect(stream.cursor).toBe('e3');
    expect(requests).toHaveLength(2);
    const reconnect = new URL(requests[1]?.url ?? '');
    expect(reconnect.searchParams.get('resume')).toBe('true');
    expect(reconnect.searchParams.get('cursor')).toBeNull();
    expect(requests[1]?.headers.get('last-event-id')).toBe('e2');
  });

  test('resumes from when it opened when it drops before its first event', async () => {
    const requests = fakeServer([
      { frames: [] },
      {
        frames: [frame('document.created', created('e1'), 'e1')],
        hang: true,
      },
    ]);
    const before = Date.now();

    const stream = new EventStream(
      macro()._client,
      {
        filters: [{ events: ['document.created'] }],
        scope: 'user',
        backoff: () => 0,
      },
      (_, delivery) => delivery.id,
    );
    const [id] = await take(stream, 1);

    expect(id).toBe('e1');
    expect(requests).toHaveLength(2);
    expect(requests[0]?.headers.get('last-event-id')).toBeNull();
    const reconnect = new URL(requests[1]?.url ?? '');
    expect(reconnect.searchParams.get('resume')).toBe('true');
    // A UUIDv7 minted when the first connection was accepted.
    const resumed = requests[1]?.headers.get('last-event-id') ?? '';
    expect(resumed[14]).toBe('7');
    const mintedMs = Number.parseInt(
      resumed.replaceAll('-', '').slice(0, 12),
      16,
    );
    expect(mintedMs).toBeGreaterThanOrEqual(before);
    expect(mintedMs).toBeLessThanOrEqual(Date.now());
  });

  test('reconnects at once after the event lagged names', async () => {
    const requests = fakeServer([
      {
        frames: [
          frame('document.created', created('e1'), 'e1'),
          frame('lagged', { type: 'lagged', last_event_id: 'e5' }),
        ],
      },
      { frames: [frame('document.created', created('e6'), 'e6')], hang: true },
    ]);

    const stream = macro().events.subscribe({ events: ['document.created'] });
    const started = performance.now();
    await take(stream, 2);

    expect(performance.now() - started).toBeLessThan(400);
    expect(new URL(requests[1]?.url ?? '').searchParams.get('resume')).toBe(
      'true',
    );
    expect(requests[1]?.headers.get('last-event-id')).toBe('e5');
  });

  test('keeps its last event when lagged names none', async () => {
    const requests = fakeServer([
      {
        frames: [
          frame('document.created', created('e1'), 'e1'),
          frame('lagged', { type: 'lagged', last_event_id: null }),
        ],
      },
      { frames: [frame('document.created', created('e2'), 'e2')], hang: true },
    ]);

    await take(macro().events.subscribe({ events: ['document.created'] }), 2);

    expect(requests[1]?.headers.get('last-event-id')).toBe('e1');
  });

  test('ends without an error when the credential is revoked', async () => {
    fakeServer([
      { frames: [frame('revoked', { type: 'revoked', reason: 'credential' })] },
    ]);

    const stream = macro().events.subscribe({ events: ['document.created'] });
    const events = await take(stream, 1);

    expect(events).toEqual([]);
    expect(stream.closeReason).toBe('revoked');
  });

  test('fails on a refused request instead of retrying', async () => {
    const requests = fakeServer([{ status: 403 }]);

    const stream = macro().events.subscribe({ events: ['document.created'] });

    await expect(take(stream, 1)).rejects.toBeInstanceOf(MacroError);
    expect(requests).toHaveLength(1);
  });

  test('falls back to the original path on servers without /events/stream', async () => {
    const requests = fakeServer([
      { status: 404 },
      { frames: [frame('document.created', created('e1'), 'e1')], hang: true },
    ]);

    await take(macro().events.subscribe({ events: ['document.created'] }), 1);

    expect(new URL(requests[1]?.url ?? '').pathname).toBe(
      '/webhook/events/stream',
    );
  });

  test('stops when its signal aborts', async () => {
    fakeServer([
      { frames: [frame('document.created', created('e1'), 'e1')], hang: true },
    ]);
    const controller = new AbortController();

    const stream = macro().events.subscribe({
      events: ['document.created'],
      signal: controller.signal,
    });
    const seen: string[] = [];
    for await (const event of stream) {
      seen.push(event.metadata.document_id);
      controller.abort();
    }

    expect(seen).toEqual(['doc_1']);
    expect(stream.closeReason).toBe('closed');
  });

  test('hydrates new families and delivers families without a hydrator raw', async () => {
    const project = {
      event_id: 'p1',
      schema_version: 1,
      event_type: 'project.created',
      metadata: {
        project_id: 'proj_1',
        parent_project_id: null,
        created_at: null,
      },
    };
    const team = {
      event_id: 't1',
      schema_version: 1,
      event_type: 'team.created',
      metadata: {
        team_id: 'team_1',
        name: 'Core',
        slug: 'core',
        owner: 'macro|owner@example.com',
      },
    };
    fakeServer([
      {
        frames: [
          frame('project.created', project, 'p1'),
          frame('team.created', team, 't1'),
        ],
        hang: true,
      },
    ]);

    const stream = macro().events.subscribe({
      events: ['project.*', 'team.created'],
    });
    const [first, second] = await take(stream, 2);

    if (first?.event_type !== 'project.created') throw new Error('narrowing');
    expect(first.project.id).toBe('proj_1');
    expect(first.parent).toBeUndefined();
    expect(second).toEqual({
      ...team,
      event_type: 'team.created',
    } as typeof second);
  });

  test('delivers an unknown member of a known family raw', async () => {
    const pinned = {
      event_id: 'c1',
      schema_version: 1,
      event_type: 'chat.pinned',
      metadata: { chat_id: 'chat_1' },
    };
    fakeServer([{ frames: [frame('chat.pinned', pinned, 'c1')], hang: true }]);

    const [event] = await take(
      macro().events.subscribe({ events: ['chat.*'] }),
      1,
    );

    expect(event as unknown).toEqual(pinned);
  });

  test('stops reading ahead of a slow consumer', async () => {
    let pulled = 0;
    const encoder = new TextEncoder();
    globalThis.fetch = (async () => {
      const body = new ReadableStream<Uint8Array>(
        {
          pull(controller) {
            pulled += 1;
            controller.enqueue(
              encoder.encode(
                frame('document.created', created(`e${pulled}`), `e${pulled}`),
              ),
            );
          },
        },
        { highWaterMark: 0 },
      );
      return new Response(body, {
        status: 200,
        headers: { 'content-type': 'text/event-stream' },
      });
    }) as unknown as typeof fetch;

    const stream = macro().events.subscribe({ events: ['document.created'] });
    const iterator = stream[Symbol.asyncIterator]();
    await iterator.next();
    await new Promise((resolve) => setTimeout(resolve, 100));

    expect(pulled).toBeLessThan(400);
    await iterator.return?.();
  });

  test('keeps its backoff after a long attempt the server never accepted', async () => {
    // A clock that jumps two and a half minutes while the second and third
    // requests are open: one is refused late (503), one is accepted (200).
    let now = 0;
    const clock = spyOn(Date, 'now').mockImplementation(() => now);
    const answers: Connection[] = [
      { status: 503 },
      { status: 503 },
      { frames: [] },
    ];
    const requests: Request[] = [];
    const server = fakeServer(answers);
    const fake = globalThis.fetch;
    globalThis.fetch = (async (input: Request | string | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      requests.push(request);
      if (requests.length === 2 || requests.length === 3) now += 150_000;
      return fake(request);
    }) as typeof fetch;
    const attempts: number[] = [];
    const controller = new AbortController();
    const stream = new EventStream(
      macro()._client,
      {
        filters: [{ events: ['document.created'] }],
        scope: 'user',
        signal: controller.signal,
        backoff: (attempt) => {
          attempts.push(attempt);
          if (attempts.length === 3) controller.abort();
          return 0;
        },
      },
      (event) => event,
    );

    try {
      for await (const _ of stream) {
        // no events
      }
    } finally {
      clock.mockRestore();
    }

    expect(server).toHaveLength(3);
    // The hung, refused attempt grows the backoff; the accepted long-lived
    // connection resets it.
    expect(attempts).toEqual([1, 2, 1]);
  });

  test('can be iterated only once', async () => {
    fakeServer([]);
    const stream = macro().events.subscribe({ events: ['document.created'] });
    stream[Symbol.asyncIterator]();

    expect(() => stream[Symbol.asyncIterator]()).toThrow(MacroError);
    stream.close();
  });

  test('refuses an empty event list', () => {
    expect(() => macro().events.subscribe({ events: [] })).toThrow(MacroError);
  });
});
