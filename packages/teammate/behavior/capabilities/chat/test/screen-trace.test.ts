import { afterAll, beforeAll, expect, test } from 'bun:test';
import { context, trace as otel, propagation } from '@opentelemetry/api';
import { AsyncLocalStorageContextManager } from '@opentelemetry/context-async-hooks';
import { W3CTraceContextPropagator } from '@opentelemetry/core';
import {
  BasicTracerProvider,
  InMemorySpanExporter,
  SimpleSpanProcessor,
} from '@opentelemetry/sdk-trace-base';
import { trace } from '../../../context/telemetry.ts';
import { listen } from '../../../events/handlers/chat.ts';
import type { Incoming } from '../entry.ts';

const exporter = new InMemorySpanExporter();
const contextManager = new AsyncLocalStorageContextManager();

// The OTel API is global: register for these tests only, and leave nothing behind.
beforeAll(() => {
  context.setGlobalContextManager(contextManager.enable());
  propagation.setGlobalPropagator(new W3CTraceContextPropagator());
  otel.setGlobalTracerProvider(
    new BasicTracerProvider({
      spanProcessors: [new SimpleSpanProcessor(exporter)],
    })
  );
});

afterAll(() => {
  otel.disable();
  propagation.disable();
  context.disable();
});

const dm: Incoming = {
  channelId: 'dm1',
  channel: 'Ada',
  mentions: [],
  entry: {
    id: 'm1',
    root: 'm1',
    thread: null,
    dm: true,
    from: 'Ada',
    sender_id: 'macro|ada@example.com',
    at: '2026-11-19T12:00:00Z',
    text: 'are you there?',
  },
};

/** Screens one message with the real trace port; returns its screen span. */
const screened = async (incoming: Incoming) => {
  exporter.reset();
  await listen(incoming, {
    chat: {
      me: async () => 'macro|agent@example.com',
      decide: async () => {
        throw new Error('a DM needs no screen');
      },
    },
    history: {
      recorded: async () => false,
      recent: async () => [],
      record: async () => undefined,
      wait: async () => true,
      answered: async () => undefined,
      waiting: async () => [],
    },
    waiting: { push: () => undefined },
    log: { event: async () => undefined },
    relevanceScreen: async () => ({ threshold: 0.6, questions: {} }),
    config: { identity: { name: 'Pip' } },
    trace,
    // No task is running: nothing is passed on.
    steer: {
      running: { all: async () => [] },
      notes: {
        add: async () => {
          throw new Error('no task is running');
        },
        status: async () => 'waiting',
        claimOrphan: async () => false,
      },
    },
    clock: { now: () => Temporal.Instant.from('2026-11-19T12:00:00Z') },
    schedules: {
      set: async () => {
        throw new Error('no task is running');
      },
      remove: async (name) => ({ kind: 'removed', name }),
    },
  });
  return exporter
    .getFinishedSpans()
    .find((span) => span.name === 'chat.screen');
};

test('the screen continues the trace of the request that posted the message', async () => {
  const sender = '0af7651916cd43dd8448eb211c80319c';
  const publish = 'b7ad6b7169203331';

  const span = await screened({
    ...dm,
    traceparent: `00-${sender}-${publish}-01`,
  });

  expect(span?.spanContext().traceId).toBe(sender);
  expect(span?.parentSpanContext?.spanId).toBe(publish);
});

test('an unsampled trace is not continued: its parent was never recorded', async () => {
  const span = await screened({
    ...dm,
    traceparent: `00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-00`,
  });

  expect(span).toBeDefined();
  expect(span?.parentSpanContext).toBeUndefined();
  expect(span?.spanContext().traceId).not.toBe(
    '0af7651916cd43dd8448eb211c80319c'
  );
});

test('without a trace from the stream the screen starts its own', async () => {
  const span = await screened(dm);

  expect(span).toBeDefined();
  expect(span?.parentSpanContext).toBeUndefined();
});
