import { expect, test } from 'bun:test';
import type { Listed } from '../../../behavior/capabilities/skills/library.ts';
import {
  type Recorded,
  replay,
} from '../../../behavior/capabilities/skills/replay.ts';
import type { History } from '../../../behavior/capabilities/skills/self.ts';
import task from '../reflect.md' with { type: 'text' };
import { parseAnswer, reflectWeek } from '../skill.ts';

const skills: readonly Listed[] = [{ source: 'macro', skill: reflectWeek }];
const at = '2026-12-04T16:00:00Z';
const since = '2026-11-27T16:00:00Z';
const history: History = {
  since,
  skills: [
    {
      skill: 'macro/log-in',
      version: 1,
      ok: 4,
      blocked: 1,
      needsOwner: 0,
      failed: 2,
    },
  ],
  changes: [],
};
const schedules = [
  {
    name: 'tick',
    when: 'every 30m',
    schedule: { every: '30m' },
    paused: false,
  },
];
const answer = {
  reflection: 'Log-in failed twice on the same site; I did those by hand.',
  proposals: [
    {
      kind: 'schedule',
      schedule: 'tick',
      change: { every: '1h' },
      why: 'Quiet week.',
    },
    {
      kind: 'ask_owner',
      question: 'Should I keep using log-in for the billing site?',
    },
  ],
};
const start: readonly Recorded[] = [
  { call: 'self.history', since, result: history },
  { call: 'self.schedules', result: schedules },
];
const think = (result: string): Recorded => ({
  call: 'self.think',
  task,
  facts: {
    ...history,
    schedules: [{ name: 'tick', when: 'every 30m', paused: false }],
  },
  result,
});

test('notes the reflection in memory and returns its proposals, changing nothing itself', async () => {
  const replayed = await replay(skills, {
    skill: 'reflect-week',
    input: {},
    at,
    steps: [
      ...start,
      think(`Here it is: ${JSON.stringify(answer)}`),
      {
        call: 'self.note',
        name: 'week-2026-12-04',
        markdown: answer.reflection,
      },
    ],
  });
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.unused).toBe(0);
  expect(replayed.ran.outcome).toEqual({
    kind: 'ok',
    output: { note: 'week-2026-12-04', proposals: answer.proposals },
  });
});

test('fails, writing nothing, when the model answer is not a usable reflection', async () => {
  const replayed = await replay(skills, {
    skill: 'reflect-week',
    input: {},
    at,
    steps: [...start, think('I had a good week!')],
  });
  expect(replayed.ran.outcome.kind).toBe('failed');
  expect(replayed.decisions.map((step) => step.call)).not.toContain(
    'self.note'
  );
});

test('proposes at most three changes', () => {
  const four = Array.from({ length: 4 }, () => ({
    kind: 'ask_owner',
    question: 'q',
  }));
  expect(
    parseAnswer(JSON.stringify({ reflection: 'r', proposals: four }))
  ).toBeUndefined();
  expect(
    parseAnswer(JSON.stringify({ reflection: 'r', proposals: [] }))
  ).toEqual({
    reflection: 'r',
    proposals: [],
  });
});
