import { expect, test } from 'bun:test';
import { wakeOrigins } from '../../context/wake-origins.ts';
import type { Origin } from '../origin.ts';
import type { Trace } from '../trace.ts';
import { spannedWakes } from '../wake.ts';

const fromOwner: Origin = {
  principal: { kind: 'owner', userId: 'macro|owner@example.com' },
  source: {
    kind: 'chat',
    channelId: 'dm-1',
    channel: 'dm',
    messageIds: ['m1'],
    dm: true,
    mentioned: false,
  },
};

const wake = {
  request: 'say hello',
  systemPrompt: 'You are an agent.',
  event: { name: 'conversations', payload: {} },
  state: {
    code: {
      catalog: '',
      script: { file: '/w/behavior/index.ts', name: 'Script' },
      describe: async () => '',
      execute: async () => ({
        kind: 'succeeded' as const,
        output: 1,
        logs: '',
      }),
    },
  },
};

const wakeId = '0190e3b0-0000-7000-8000-00000000000f';

/** A trace that keeps each span's attributes. */
const recording = () => {
  const spans: Record<string, unknown>[] = [];
  const trace: Trace = (_name, run) => {
    const attributes: Record<string, unknown> = {};
    spans.push(attributes);
    return run({
      set: (key, value) => {
        attributes[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  return { spans, trace };
};

test("a wake's origin is on its span and kept for its scripts while it runs, and dropped after", async () => {
  const origins = wakeOrigins();
  const { spans, trace } = recording();
  let during: Origin | undefined;
  let token: string | undefined;
  let given: Origin | undefined;
  const agent = spannedWakes({
    trace,
    wakeId: () => wakeId,
    origin: async () => fromOwner,
    origins,
    run: async (_wake, id, _span, origin) => {
      token = origins.tokenOf(id);
      during = origins.byToken(token ?? '');
      given = origin;
      return { kind: 'done', reply: 'ok' };
    },
  });
  await agent.wake(wake);
  expect(given).toEqual(fromOwner);
  expect(during).toEqual(fromOwner);
  expect(origins.tokenOf(wakeId)).toBeUndefined();
  expect(origins.byToken(token ?? '')).toBeUndefined();
  expect(spans[0]).toMatchObject({
    'agent.wake.source': 'chat',
    'agent.wake.principal': 'owner',
    'chat.channel_id': 'dm-1',
  });
  // Never a user id (an email) on a span.
  expect(JSON.stringify(spans)).not.toContain('@');
});

test('a wake told its origin ahead takes that one, not the one its event gives', async () => {
  const origins = wakeOrigins();
  const job: Origin = {
    principal: { kind: 'self' },
    source: { kind: 'task', taskId: 'j1' },
  };
  origins.expect(wake.request, job);
  let given: Origin | undefined;
  await spannedWakes({
    trace: recording().trace,
    wakeId: () => wakeId,
    origin: async () => fromOwner,
    origins,
    run: async (_wake, _id, _span, origin) => {
      given = origin;
      return { kind: 'done', reply: 'ok' };
    },
  }).wake(wake);
  expect(given).toEqual(job);
});
