import { expect, test } from 'bun:test';
import type { HarnessPorts } from '../../context/harness.ts';
import { finishWake, outOfCredits } from '../billing.ts';

const relayed = (
  answer: (request: Request) => Response | Promise<Response>
) => {
  const sent: Request[] = [];
  const spans: Record<string, unknown>[] = [];
  const relay: HarnessPorts = {
    relay: async () => ({ url: 'http://relay/', token: 'capability' }),
    fetch: async (request: Request) => {
      sent.push(request);
      return answer(request);
    },
    trace: (name, run) => {
      const span: Record<string, unknown> = { name };
      spans.push(span);
      return run({
        set: (key, value) => {
          span[key] = value;
        },
        traceparent: () => undefined,
      });
    },
    timeoutMs: 50,
  };
  return { sent, spans, relay };
};

test('finishing posts through the relay in a span, and every failure is a value', async () => {
  const ok = relayed(() => Response.json({ finished: true }));
  expect(await finishWake(ok.relay, 'wake-1')).toEqual({
    outcome: 'finished',
  });
  const [request] = ok.sent;
  expect(request?.url).toBe('http://relay/brain/teammate/wakes/wake-1/finish');
  expect(request?.headers.get('authorization')).toBe('Bearer capability');
  expect(ok.spans).toEqual([
    {
      name: 'agent.wake.finish',
      'agent.wake_id': 'wake-1',
      'agent.wake.finish.outcome': 'finished',
    },
  ]);

  expect(
    await finishWake(
      relayed(() => Response.json({ finished: false })).relay,
      'wake-1'
    )
  ).toEqual({ outcome: 'unknown' });
  expect(
    await finishWake(
      relayed(() => new Response(null, { status: 503 })).relay,
      'wake-1'
    )
  ).toEqual({ outcome: 'refused', status: 503 });
  expect(
    await finishWake(relayed(() => Response.json({ what: 1 })).relay, 'w')
  ).toEqual({ outcome: 'malformed' });
  expect(
    await finishWake(
      relayed(() => {
        throw new TypeError('unreachable');
      }).relay,
      'wake-1'
    )
  ).toEqual({ outcome: 'unreachable', error: 'TypeError: unreachable' });
});

test('a refused finish records its status on the span', async () => {
  const refused = relayed(() => new Response(null, { status: 503 }));
  await finishWake(refused.relay, 'wake-1');
  expect(refused.spans).toEqual([
    {
      name: 'agent.wake.finish',
      'agent.wake_id': 'wake-1',
      'agent.wake.finish.outcome': 'refused',
      'agent.wake.finish.status': 503,
    },
  ]);
});

test('a harness that never answers does not hold the wake: the finish gives up in time', async () => {
  const hung = relayed(() => new Promise<Response>(() => undefined));
  const started = performance.now();
  expect(await finishWake(hung.relay, 'wake-1')).toEqual({
    outcome: 'unreachable',
    error: 'TimeoutError: the harness did not answer in time',
  });
  expect(performance.now() - started).toBeLessThan(2_000);
});

test('out of AI credits is the gateway code as a token, wherever a message starts, never the prose', () => {
  expect(outOfCredits('out_of_ai_credits: add credits')).toBe(true);
  expect(
    outOfCredits(
      'provider_error: 403 {"error":{"message":"out_of_ai_credits: add credits"}}'
    )
  ).toBe(true);
  expect(outOfCredits('provider_error: not_out_of_ai_credits: x')).toBe(false);
  expect(outOfCredits('provider_error: out_of_ai_credits')).toBe(false);
  expect(
    outOfCredits(
      "provider_error: 403 You've used this period's included AI. Add credits or turn on automatic reload to keep going."
    )
  ).toBe(false);
});
