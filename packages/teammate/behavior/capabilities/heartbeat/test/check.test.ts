import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import { log as makeLog } from '../../../context/log.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { checkWithin } from '../../../events/handlers/heartbeat.ts';
import type { StuckCheck } from '../stuck.ts';
import type { Stale } from '../tick.ts';

test('a check goes ahead within the limits, then waits an hour, and never past most of the budget', async () => {
  const disk = memoryDisk();
  let now = '2026-12-01T12:00:00Z';
  const clock = { ...fixedClock(now), now: () => Temporal.Instant.from(now) };
  const pushed: StuckCheck[] = [];
  let spent = 0;
  const check = checkWithin({
    trace: passthrough,
    clock,
    disk,
    log: makeLog({ disk, join, directory: '/log', clock }),
    budgetToday: async () => ({
      spent,
      perDayUsd: 10,
      began: Temporal.Instant.from('2026-12-01T00:00:00Z'),
    }),
    stuckChecks: {
      push: async (check) => {
        pushed.push(check);
      },
    },
    heartbeat: { paths: { checks: '/run/heartbeat/checks.json' } },
  });
  const stale: Stale = { kinds: ['blocked'], fresh: 1 };

  expect((await check('P', stale)).kind).toBe('started');
  expect(pushed).toEqual([{ prompt: 'P', kinds: ['blocked'], fresh: 1 }]);
  expect(await check('P', stale)).toEqual({ kind: 'held', why: 'recent' });

  now = '2026-12-01T13:30:00Z';
  spent = 8;
  expect(await check('P', stale)).toEqual({ kind: 'held', why: 'budget' });
  spent = 0;
  expect((await check('P', stale)).kind).toBe('started');
  expect(pushed).toHaveLength(2);
});
