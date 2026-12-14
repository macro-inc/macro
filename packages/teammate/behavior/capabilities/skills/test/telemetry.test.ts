import { expect, test } from 'bun:test';
import { z } from 'zod';
import type { Trace } from '../../../agent/trace.ts';
import type { Stepped } from '../../browser/browse.ts';
import type { Kit } from '../kit.ts';
import { run } from '../library.ts';
import { skill } from '../skill.ts';
import { runAttributes, tally, traced, workLogLine } from '../telemetry.ts';
import { unusedSelf } from './fakes.ts';

const page: Stepped = {
  url: 'https://app.test/home?token=secret',
  title: 'Home',
};
const item = { teamId: 't', itemId: 'i', name: 'App', kind: 'login' as const };

const kit: Kit = {
  subgoal: async () => ({
    status: 'done',
    reason: 'done',
    detail: 'there',
    page,
  }),
  open: async () => page,
  captcha: async () => true,
  page: async () => page,
  paste: async () => page,
  enter: async () => page,
  vault: { usable: async () => true, newLogin: async () => item },
  mailbox: {
    address: async () => 'me@agents.example',
    expect: async () => {},
    code: async () => '123456',
    link: async () => undefined,
  },
  chat: {
    ask: async () => {
      throw new Error('asked');
    },
  },
  verify: async (_claim, _proof, output) => output,
  self: unusedSelf,
  profile: async () => ({}),
  now: () => '2026-12-01T12:00:00Z',
};

const signIn = skill({
  name: 'sign-in',
  version: 4,
  useWhen: 'Use when testing telemetry.',
  input: z.object({}),
  output: z.object({ ok: z.boolean() }),
  needs: { browser: true, secrets: ['copy'] },
  run: async (s) => {
    await s.open('https://app.test/login?next=%2Fhome');
    await s.subgoal({ goal: 'Get to the form' });
    await s.paste({ item, field: 'password' }, 'the password field');
    return s.verify('signed in', { urlIncludes: 'app.test' }, { ok: true });
  },
});

test('a run is one span with its outcome, each step a child, and a work-log line of what it touched', async () => {
  const spans: { name: string; attributes: Record<string, unknown> }[] = [];
  const trace: Trace = (name, body) => {
    const attributes: Record<string, unknown> = {};
    spans.push({ name, attributes });
    return body({
      set: (key, value) => {
        attributes[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  const counts = tally();
  const ran = await run(
    [{ source: 'macro', skill: signIn }],
    traced(kit, trace, counts),
    {
      name: 'sign-in',
      input: {},
    }
  );
  expect(runAttributes(ran, counts, '0.2.0')).toEqual({
    'skill.name': 'macro/sign-in',
    'skill.version': 4,
    'skill.source': 'macro',
    'skill.outcome': 'ok',
    'skill.subgoals': 1,
    'skill.steps': 3,
    'runtime.version': '0.2.0',
  });
  expect(spans.map((span) => span.name)).toEqual([
    'skill.grant',
    'skill.subgoal',
    'skill.grant',
    'skill.grant',
  ]);
  expect(spans[1]?.attributes).toEqual({
    'skill.subgoal.status': 'done',
    'skill.subgoal.reason': 'done',
    'skill.subgoal.goal_length': 15,
  });
  // Hosts and item names only: never a path, a query or a value.
  expect(workLogLine(ran, counts)).toEqual({
    skill: 'macro/sign-in',
    version: 4,
    source: 'macro',
    outcome: 'ok',
    subgoals: 1,
    steps: 3,
    touched: [
      { call: 'open', host: 'app.test' },
      { call: 'subgoal', host: 'app.test' },
      { call: 'paste', item: 'App', field: 'password' },
      { call: 'verify' },
    ],
  });
});
