import { expect, test } from 'bun:test';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import type { Sealed } from '../../../agent/origin.ts';
import { scheduleAction } from '../index.ts';

const now = Temporal.Instant.from('2026-01-05T10:00:00Z');
const clock = { now: () => now, sleep: async () => {} };

const heartbeat: Sealed = {
  origin: { principal: { kind: 'self' }, source: { kind: 'heartbeat' } },
  seal: 'sealed-by-the-agent',
};

const needs = (wakeOrigin: () => Sealed | undefined) => {
  const schedules = scheduler({ store: memoryStore(), clock, tz: 'UTC' });
  return { schedules, context: { schedules, wakeOrigin } };
};

test('a schedule that wakes the agent keeps the sealed origin of the wake that set it, as it was given', async () => {
  const { schedules, context } = needs(() => heartbeat);
  await scheduleAction(context, {
    name: 'standup',
    schedule: { every: '1d' },
    wake: 'post the standup',
  });
  const [status] = await schedules.list();
  expect(status?.schedule.data).toEqual({
    wake: 'post the standup',
    ...heartbeat,
  });
});

test('outside a wake it records none', async () => {
  const { schedules, context } = needs(() => undefined);
  await scheduleAction(context, {
    name: 'standup',
    schedule: { every: '1d' },
    wake: 'post the standup',
  });
  const [status] = await schedules.list();
  expect(status?.schedule.data).toEqual({ wake: 'post the standup' });
});
