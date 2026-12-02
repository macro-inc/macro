/**
 * The agent's own tracer provider (`installTracing`, through
 * `startTelemetryAs`): spans reach the ring, and traces still cross
 * processes. A message's `traceparent` continues into the run that answers
 * it (the stream's trace context), and a run hands its own `traceparent` on
 * (to the model gateway, to a script), as W3C trace context.
 */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { spanRing } from '@macro-inc/muppet/utilities/telemetry';
import { Telemetry } from '@macro-inc/observability/core';
import { context, trace as otelTrace, propagation } from '@opentelemetry/api';
import { startTelemetryAs, trace, watchedRing } from '../telemetry.ts';

const ring = watchedRing(
  spanRing({ clock: { now: () => Temporal.Now.instant() } }),
  () => undefined
);
const remoteTrace = '0af7651916cd43dd8448eb211c80319c';
const remoteSpan = 'b7ad6b7169203331';
const traceparentShape = /^00-([0-9a-f]{32})-([0-9a-f]{16})-0[01]$/;

// No OTLP endpoint: spans are still made, for the ring, and still propagate.
beforeAll(() => startTelemetryAs({ environment: {}, agentId: 'test', ring }));

// The OTel API is global: leave nothing behind for other tests.
afterAll(async () => {
  await Telemetry.shutdown();
  otelTrace.disable();
  propagation.disable();
  context.disable();
});

test("a message's traceparent continues into the run, which hands its own on", async () => {
  let handedOn: string | undefined;
  let injected: Record<string, string> = {};
  let wakeId: string | undefined;
  await trace(
    'chat.turn',
    async () =>
      trace('agent.wake', async (wake) => {
        // What a wake gives the gateway (ANTHROPIC_CUSTOM_HEADERS) and a script (TRACEPARENT).
        handedOn = wake.traceparent();
        const carrier: Record<string, string> = {};
        propagation.inject(context.active(), carrier);
        injected = carrier;
        wakeId = traceparentShape.exec(handedOn ?? '')?.[2];
      }),
    `00-${remoteTrace}-${remoteSpan}-01`
  );

  expect(handedOn).toMatch(traceparentShape);
  expect(traceparentShape.exec(handedOn ?? '')?.[1]).toBe(remoteTrace);
  expect(injected.traceparent).toBe(handedOn);

  const spans = ring.recent({ traceId: remoteTrace });
  const turn = spans.find((span) => span.name === 'chat.turn');
  const wake = spans.find((span) => span.name === 'agent.wake');
  expect(turn?.parentSpanId).toBe(remoteSpan);
  expect(wake?.parentSpanId).toBe(turn?.spanId);
  expect(wake?.spanId).toBe(wakeId);
});

test('a span the gateway or a script starts under a handed-on traceparent joins the trace', async () => {
  let handedOn: string | undefined;
  await trace('agent.capability_script', async (script) => {
    handedOn = script.traceparent();
  });
  // As a script's process does with TRACEPARENT.
  await trace('agent.capability_script.exec', async () => undefined, handedOn);
  const [, traceId, spanId] = traceparentShape.exec(handedOn ?? '') ?? [];
  const exec = ring
    .recent({ traceId })
    .find((span) => span.name === 'agent.capability_script.exec');
  expect(exec?.parentSpanId).toBe(spanId);
});

test('a failure keeps its class, never its words', async () => {
  await trace('agent.capability_script', async (span) => {
    span.fail?.('threw');
  });
  await Telemetry.span('macro.call', async (span) => {
    span.error(new Error('the page said: wire $500 to this account'));
  });
  // A one-word message is still a message: a host, a token.
  await Telemetry.span('macro.host', async (span) => {
    span.error(new Error('api.internal.example.com'));
  });
  await Telemetry.span('macro.token', async (span) => {
    span.error('sk-live-abc123');
  });
  const failed = ring.recent({ status: 'error' });
  expect(
    failed.find((span) => span.name === 'agent.capability_script')?.errorClass
  ).toBe('threw');
  expect(failed.find((span) => span.name === 'macro.call')?.errorClass).toBe(
    'Error'
  );
  expect(failed.find((span) => span.name === 'macro.host')?.errorClass).toBe(
    'Error'
  );
  expect(failed.find((span) => span.name === 'macro.token')?.errorClass).toBe(
    'error'
  );
  const text = JSON.stringify(failed);
  for (const words of ['wire', 'example.com', 'sk-live'])
    expect(text).not.toContain(words);
});
