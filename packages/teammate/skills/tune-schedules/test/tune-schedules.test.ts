import { expect, test } from 'bun:test';
import type { Listed } from '../../../behavior/capabilities/skills/library.ts';
import { replay } from '../../../behavior/capabilities/skills/replay.ts';
import { tuneSchedules } from '../skill.ts';

const skills: readonly Listed[] = [{ source: 'macro', skill: tuneSchedules }];
const input = {
  schedule: 'tick',
  change: { every: '1h' },
  why: 'Most ticks this week found nothing to do.',
  cause: 'reflection week-2026-12-04',
};
const proposal = {
  kind: 'schedule' as const,
  name: 'tick',
  timing: { every: '1h' },
  why: input.why,
  cause: input.cause,
};

test('proposes the new timing, and reports the schedule as it now is', async () => {
  const replayed = await replay(skills, {
    skill: 'tune-schedules',
    input,
    at: '2026-12-04T12:00:00Z',
    steps: [
      { call: 'self.propose', proposal, result: { kind: 'applied', id: 'c1' } },
      {
        call: 'self.schedules',
        result: [
          {
            name: 'tick',
            when: 'every 1h',
            schedule: { every: '1h' },
            paused: false,
          },
        ],
      },
    ],
  });
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.ran.outcome).toEqual({
    kind: 'ok',
    output: { changeId: 'c1', schedule: 'tick', when: 'every 1h' },
  });
});

test('is blocked with the limit that refused it', async () => {
  const replayed = await replay(skills, {
    skill: 'tune-schedules',
    input,
    at: '2026-12-04T12:00:00Z',
    steps: [
      {
        call: 'self.propose',
        proposal,
        result: { kind: 'refused', reason: '"tick" already changed today' },
      },
    ],
  });
  expect(replayed.ran.outcome).toEqual({
    kind: 'blocked',
    reason: '"tick" already changed today',
  });
});

test('can only read and propose: no browser, vault or mailbox', () => {
  expect(tuneSchedules.needs).toEqual({ self: ['read', 'propose'] });
});
