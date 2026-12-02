import { expect, test } from 'bun:test';
import { type Origin, wakeTokenVariable } from '../../agent/origin.ts';
import type { Trace } from '../../agent/trace.ts';
import {
  sealClient,
  sealHandler,
  sealOutcomeAttribute,
} from '../origin-seal.ts';
import { sealKeyFrom, seals } from '../seals.ts';
import { wakeOrigins } from '../wake-origins.ts';

const keyHeader = 'x-key';
const sealing = seals(async () => sealKeyFrom('the agent key'));
const fromOwner: Origin = {
  principal: { kind: 'owner', userId: 'macro|owner@example.com' },
  source: { kind: 'heartbeat' },
};

/** Each seal span's outcome, in order. */
const outcomes: unknown[] = [];
const trace: Trace = (_name, run) =>
  run({
    set: (name, value) => {
      if (name === sealOutcomeAttribute) outcomes.push(value);
    },
    traceparent: () => undefined,
  });

/** A script's client wired to the agent's handler, as the relay would. */
const wired = (token: string | undefined) => {
  const origins = wakeOrigins();
  origins.set('w1', fromOwner);
  const handler = sealHandler({ origins, seals: sealing, trace });
  const client = sealClient({
    environment: {
      [wakeTokenVariable]: token ?? origins.tokenOf('w1'),
    },
    relay: async () => ({ url: 'http://relay', token: 'relay-key' }),
    keyHeader,
    send: handler,
  });
  return { origins, client, handler };
};

test("a script's wake has the agent's process seal its origin, handed on, for what it names", async () => {
  const { client } = wired(undefined);
  outcomes.length = 0;
  const sealed = await client('job:j1:abc');
  expect(outcomes).toEqual(['sealed']);
  expect(sealed?.origin).toEqual(fromOwner);
  expect(
    await sealing.verify(sealed ?? { origin: fromOwner }, 'job:j1:abc')
  ).toBe(true);
  // Bound to what it was asked for, and nothing else.
  expect(
    await sealing.verify(sealed ?? { origin: fromOwner }, 'job:j2:abc')
  ).toBe(false);
});

test("a token that isn't a running wake's seals nothing; no token asks nothing", async () => {
  outcomes.length = 0;
  expect(await wired('guessed').client('job:j1:abc')).toBeUndefined();
  expect(outcomes).toEqual(['no_wake']);
  const ended = wired(undefined);
  ended.origins.delete('w1');
  expect(await ended.client('job:j1:abc')).toBeUndefined();
  const none = sealClient({
    environment: {},
    relay: async () => {
      throw new Error('no relay is asked');
    },
    keyHeader,
    send: async () => {
      throw new Error('nothing is sent');
    },
  });
  expect(await none('job:j1:abc')).toBeUndefined();
});

test('the handler takes only a seal request, by POST, at its one route', async () => {
  const { handler } = wired(undefined);
  const post = (path: string, body: unknown) =>
    handler(
      new Request(`http://relay/local/origin/${path}`, {
        method: 'POST',
        body: JSON.stringify(body),
      })
    );
  outcomes.length = 0;
  expect((await post('other', {})).status).toBe(404);
  expect((await post('seal', { bound: 'x' })).status).toBe(400);
  expect(
    (
      await handler(
        new Request('http://relay/local/origin/seal', { method: 'GET' })
      )
    ).status
  ).toBe(405);
  expect(outcomes).toEqual(['bad_request', 'bad_request', 'bad_request']);
});

test("an answer that doesn't read throws: work handed over never quietly loses who asked", async () => {
  const client = sealClient({
    environment: { [wakeTokenVariable]: 't' },
    relay: async () => ({ url: 'http://relay', token: 'k' }),
    keyHeader,
    send: async () => Response.json({ nope: true }),
  });
  await expect(client('job:j1:abc')).rejects.toThrow();
});
