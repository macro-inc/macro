import { afterEach, describe, expect, spyOn, test } from 'bun:test';
import {
  type AgentMailEvent,
  hydrateAgentMailEvent,
} from '../src/events/hydrate/agentMail';
import type { EventMap } from '../src/events/types';
import { Macro } from '../src/macro';
import type { MacroClient } from '../src/utils/client';

const client = {} as unknown as MacroClient;

describe('hydrateAgentMailEvent', () => {
  test('mail.received carries the mailbox message, risk and trace', () => {
    const event = {
      event_type: 'mail.received',
      metadata: {
        messageId: 'msg-1',
        receivedAt: '2026-12-01T10:00:00Z',
        injectionRisk: 'medium',
        traceparent: '00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01',
      },
    } as AgentMailEvent;

    const hydrated: EventMap['mail.received'] | undefined =
      hydrateAgentMailEvent(client, event);

    expect(hydrated?.event_type).toBe('mail.received');
    expect(hydrated?.message.id).toBe('msg-1');
    expect(hydrated?.receivedAt).toEqual(new Date('2026-12-01T10:00:00Z'));
    expect(hydrated?.injectionRisk).toBe('medium');
    expect(hydrated?.traceparent).toBe(
      '00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01',
    );
  });

  test('a delivery without a trace has no traceparent', () => {
    const event = {
      event_type: 'mail.received',
      metadata: {
        messageId: 'msg-2',
        receivedAt: '2026-12-01T10:00:00Z',
        injectionRisk: 'none',
      },
    } as AgentMailEvent;

    expect(hydrateAgentMailEvent(client, event)?.traceparent).toBeUndefined();
  });

  test('an event type from a newer server is skipped instead of throwing', () => {
    const warn = spyOn(console, 'warn').mockImplementation(() => {});
    const fromNewerServer = JSON.parse(
      '{"event_type":"mail.bounced","metadata":{}}',
    );

    expect(hydrateAgentMailEvent(client, fromNewerServer)).toBeUndefined();
    expect(warn).toHaveBeenCalledTimes(1);
    warn.mockRestore();
  });
});

describe('macro.events', () => {
  const originalFetch = globalThis.fetch;
  afterEach(() => {
    globalThis.fetch = originalFetch;
  });

  test('an agent listening for mail.received gets the hydrated event', async () => {
    const received = {
      event_type: 'mail.received',
      metadata: {
        messageId: 'msg-1',
        receivedAt: '2026-12-01T10:00:00Z',
        injectionRisk: 'none',
      },
    };
    let request: Request | undefined;
    globalThis.fetch = (async (input) => {
      request = input instanceof Request ? input : new Request(input);
      return new Response(
        `event: mail.received\ndata: ${JSON.stringify(received)}\n\n`,
        { status: 200, headers: { 'content-type': 'text/event-stream' } },
      );
    }) as typeof fetch;
    const delivered = Promise.withResolvers<EventMap['mail.received']>();

    const macro = new Macro({
      token: 'agent-token',
      hosts: { storage: 'https://storage.example.test' },
    });
    macro.events.on('mail.received', (event) => delivered.resolve(event));
    const stop = await macro.events.listen({
      filters: [{ events: ['mail.received'] }],
    });
    const event = await delivered.promise;
    stop();

    expect(event.message.id).toBe('msg-1');
    expect(event.injectionRisk).toBe('none');
    const url = new URL(request?.url ?? '');
    expect(JSON.parse(url.searchParams.get('filters') ?? '[]')).toEqual([
      { events: ['mail.received'] },
    ]);
  });
});
