import { expect, test } from 'bun:test';
import {
  type Fired,
  memoryStore,
  scheduler,
} from '@macro-inc/muppet/utilities/schedules';
import { fixedClock } from '../../../context/test/fakes.ts';
import {
  actionOf,
  ensureSchedules,
  reflection,
  restartCheck,
  revertsSchedule,
  standing,
  tick,
  watched,
} from '../schedules.ts';

const schedules = () =>
  scheduler({
    store: memoryStore(),
    clock: fixedClock('2026-11-09T15:00:00Z'),
    tz: 'America/New_York',
  });

test('the standing schedules are added when missing, and the tick is every half hour with catch-up', async () => {
  const clock = schedules();
  await ensureSchedules(clock);
  const status = (await clock.list()).find(({ name }) => name === tick);
  expect(status?.name).toBe(tick);
  expect(status?.when).toBe('every hour at minute 1 and 31');
  expect(status?.next).toBe('2026-11-09T15:01:00Z');
  expect(standing[tick]).toMatchObject({ catchUp: true });
  const weekly = (await clock.list()).find(({ name }) => name === reflection);
  expect(weekly?.when).toContain('Friday');
  expect(weekly?.schedule.data).toEqual({
    wake: expect.stringContaining("runSkill(context, { name: 'reflect-week'"),
  });
  expect(
    (await clock.list()).find(({ name }) => name === revertsSchedule)?.when
  ).toBe('every 10m');
  // The restart check is set only while a restart is pending, never standing.
  expect((await clock.list()).some(({ name }) => name === restartCheck)).toBe(
    false
  );
});

test('a schedule the agent changed, or paused, keeps its timing and pause, only marked internal', async () => {
  const clock = schedules();
  await clock.set(tick, {
    every: '2h',
    why: 'the agent slowed its own heartbeat',
  });
  await clock.pause(tick);
  await ensureSchedules(clock);
  const status = (await clock.list()).find(({ name }) => name === tick);
  expect(status?.schedule).toEqual({
    every: '2h',
    why: 'the agent slowed its own heartbeat',
    internal: true,
  });
  expect(status?.paused).toBe(true);
});

test('every standing schedule is marked internal, so the status line never offers it', async () => {
  const clock = schedules();
  await ensureSchedules(clock);
  const listed = await clock.list();
  expect(listed.map(({ name }) => name).sort()).toEqual(
    Object.keys(standing).sort()
  );
  for (const status of listed) expect(status.schedule.internal).toBe(true);
});

const fired = (data: Readonly<Record<string, string>>): Fired => ({
  name: 'x',
  due: 'd',
  data: { ...data },
});

test('a schedule acts by itself only when its data says how', () => {
  expect(actionOf({ name: 'x', due: 'd' }, true)).toEqual({ kind: 'none' });
  expect(actionOf(fired({ note: 'for a handler' }), true)).toEqual({
    kind: 'none',
  });
  expect(actionOf(fired({ dmOwner: 'the twilio thing' }), true)).toEqual({
    kind: 'dm',
    text: 'the twilio thing',
    thenRemove: false,
  });
  expect(actionOf(fired({ wake: 'check the deploy' }), true)).toEqual({
    kind: 'wake',
    text: 'check the deploy',
    thenRemove: false,
  });
});

test('a watch does nothing until its file exists, then acts once and ends itself', () => {
  const watch = fired({ dmOwner: 'here', ifFile: '/tmp/DELIVERED' });
  expect(watched(watch)).toBe('/tmp/DELIVERED');
  expect(watched(fired({ dmOwner: 'here' }))).toBeUndefined();
  expect(actionOf(watch, false)).toEqual({ kind: 'none' });
  expect(actionOf(watch, true)).toEqual({
    kind: 'dm',
    text: 'here',
    thenRemove: true,
  });
});
