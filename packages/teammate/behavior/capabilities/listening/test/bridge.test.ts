import { expect, test } from 'bun:test';
import { listeningClient, listeningHandler } from '../bridge.ts';
import type { Now, Start } from '../wire.ts';

test("a script's startListening and stopListening reach the agent's one session over the relay, refusals included", async () => {
  const started: Start[] = [];
  const now: Now = {
    id: 'session-1',
    purpose: 'listen to the demo',
    since: '2026-12-03T10:00:00Z',
    endsAt: '2026-12-03T10:10:00Z',
  };
  const handle = listeningHandler({
    start: async (start) => {
      if (started.length > 0) throw new Error('already listening');
      started.push(start);
      return now;
    },
    stop: async () => undefined,
    now: async () => now,
  });
  const sentTo: string[] = [];
  const client = listeningClient({
    relay: async () => ({
      url: 'http://127.0.0.1:4100',
      token: 'relay-capability',
    }),
    keyHeader: 'x-macro-user-api-key',
    send: (request) => {
      sentTo.push(
        `${request.url} ${request.headers.get('x-macro-user-api-key')}`
      );
      return handle(request);
    },
  });

  expect(
    await client.start({ purpose: 'listen to the demo', listenFor: 'applause' })
  ).toEqual(now);
  expect(started).toEqual([
    { purpose: 'listen to the demo', listenFor: 'applause' },
  ]);
  await expect(client.start({ purpose: 'again' })).rejects.toThrow(
    'already listening'
  );
  expect(await client.now()).toEqual(now);
  expect(await client.stop()).toBeUndefined();
  expect(sentTo[0]).toBe(
    'http://127.0.0.1:4100/local/listening/start relay-capability'
  );
});
