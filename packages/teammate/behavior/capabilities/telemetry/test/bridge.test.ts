import { expect, test } from 'bun:test';
import {
  type SpanRecord,
  spanRing,
} from '@macro-inc/muppet/utilities/telemetry';
import { telemetryClient, telemetryHandler } from '../bridge.ts';

const keyHeader = 'x-key';
const span: SpanRecord = {
  traceId: 't1',
  spanId: 's1',
  name: 'agent.capability_script',
  start: '2026-12-01T10:00:00Z',
  durationMs: 12,
  status: 'error',
  errorClass: 'threw',
  attributes: { 'agent.script_failure': 'threw' },
};

/** A script's client wired straight to the agent's handler, as the relay would. */
const wired = () => {
  const ring = spanRing({
    clock: { now: () => Temporal.Instant.from('2026-12-01T10:05:00Z') },
  });
  const handler = telemetryHandler(ring);
  const seen: { readonly url: string; readonly key: string | null }[] = [];
  const client = telemetryClient({
    relay: async () => ({ url: 'http://relay', token: 'secret' }),
    keyHeader,
    send: async (request) => {
      seen.push({ url: request.url, key: request.headers.get(keyHeader) });
      return handler(request);
    },
  });
  return { ring, client, seen };
};

test("a script reads the agent's ring through the relay, with the relay's capability", async () => {
  const { ring, client, seen } = wired();
  ring.record(span);
  ring.record({ ...span, spanId: 's2', status: 'ok', name: 'agent.wake' });
  expect(await client.recent({ status: 'error' })).toEqual([span]);
  expect(seen[0]?.url).toBe('http://relay/local/telemetry/recent');
  expect(seen[0]?.key).toBe('secret');
});

test("what the agent's side refuses comes back as the script's error", async () => {
  const { client } = wired();
  await expect(client.recent({ since: 'yesterday' })).rejects.toThrow(
    'yesterday is not a length of time'
  );
});

test('the handler takes only a span filter, by POST, at its one route', async () => {
  const handler = telemetryHandler(wired().ring);
  const post = (path: string, body: unknown) =>
    handler(
      new Request(`http://relay/local/telemetry/${path}`, {
        method: 'POST',
        body: JSON.stringify(body),
      })
    );
  expect((await post('other', {})).status).toBe(404);
  expect((await post('recent', { status: 'nope' })).status).toBe(400);
  expect(
    (
      await handler(
        new Request('http://relay/local/telemetry/recent', { method: 'GET' })
      )
    ).status
  ).toBe(405);
});
