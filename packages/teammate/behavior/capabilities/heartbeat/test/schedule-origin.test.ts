import { expect, test } from 'bun:test';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import type { Sealed } from '../../../agent/origin.ts';
import { passthrough } from '../../../agent/trace.ts';
import { scheduleBound } from '../../../context/bounds.ts';
import { originStore } from '../../../context/origin-store.ts';
import { join, memoryDisk } from '../../../context/test/fakes.ts';
import { scheduleAction } from '../index.ts';

const now = Temporal.Instant.from('2026-01-05T10:00:00Z');
const clock = { now: () => now, sleep: async () => {} };

const heartbeat: Sealed = {
  origin: { principal: { kind: 'self' }, source: { kind: 'heartbeat' } },
  seal: 'sealed-by-the-agent',
};

const needs = (sealed: Sealed | undefined) => {
  const schedules = scheduler({ store: memoryStore(), clock, tz: 'UTC' });
  const setBy = {
    schedules: originStore({
      disk: memoryDisk(),
      join,
      directory: 'run/origins/schedules',
    }),
  };
  const asked: string[] = [];
  return {
    schedules,
    setBy,
    asked,
    context: {
      schedules,
      setBy,
      trace: passthrough,
      sealForWake: async (bound: string) => {
        asked.push(bound);
        return sealed;
      },
    },
  };
};

test('a schedule that wakes the agent keeps who set it apart, sealed for its name and request', async () => {
  const { schedules, setBy, asked, context } = needs(heartbeat);
  await scheduleAction(context, {
    name: 'standup',
    schedule: { every: '1d' },
    wake: 'post the standup',
  });
  const [status] = await schedules.list();
  // Never in its data, which is committed: an origin names people.
  expect(status?.schedule.data).toEqual({ wake: 'post the standup' });
  expect(asked).toEqual([
    scheduleBound('standup', { wake: 'post the standup' }),
  ]);
  expect(await setBy.schedules.read('standup')).toEqual(heartbeat);
});

test('outside a wake it records none', async () => {
  const { schedules, setBy, context } = needs(undefined);
  await scheduleAction(context, {
    name: 'standup',
    schedule: { every: '1d' },
    wake: 'post the standup',
  });
  const [status] = await schedules.list();
  expect(status?.schedule.data).toEqual({ wake: 'post the standup' });
  expect(await setBy.schedules.read('standup')).toBeUndefined();
});

test('set again with nobody behind it, a schedule forgets who set it before', async () => {
  const { setBy, context } = needs(heartbeat);
  await scheduleAction(context, {
    name: 'standup',
    schedule: { every: '1d' },
    wake: 'post the standup',
  });
  await scheduleAction(
    { ...context, sealForWake: async () => undefined },
    { name: 'standup', schedule: { every: '2d' }, wake: 'post the standup' }
  );
  expect(await setBy.schedules.read('standup')).toBeUndefined();
});
