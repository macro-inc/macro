import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import { announceMove, movedWake } from '../notice.ts';

const record = {
  from: 'a'.repeat(40),
  version: '0.2.0',
  dropped: ['behavior/index.ts'],
  unloadable: ['weather'],
};

const clock = {
  now: () => Temporal.Instant.from('2026-12-01T12:00:00Z'),
  sleep: async () => {},
};

/** A teammate just moved: the record on disk, and everything it reaches. */
const moved = (options: { readonly send?: () => Promise<void> } = {}) => {
  const files = new Map<string, string>([
    ['/w/state/memory/migration/moved.json', JSON.stringify(record)],
  ]);
  const sent: { to: string; text: string }[] = [];
  const logged: object[] = [];
  const context = {
    state: { memory: (owner: string) => `/w/state/memory/${owner}` },
    join,
    disk: {
      read: async (path: string) => files.get(path),
      write: async (path: string, text: string) => {
        files.set(path, text);
      },
    },
    authority: { owner: () => 'macro|owner@example.com' },
    clock,
    log: {
      event: async (_stream: string, entry: object) => void logged.push(entry),
    },
    tell: async (to: string, text: string) => {
      await options.send?.();
      sent.push({ to, text });
    },
  };
  const schedules = scheduler({ store: memoryStore(), clock, tz: 'UTC' });
  return { files, sent, logged, context, schedules };
};

test('after a move, its owner is told once what was left out, and the agent is woken to hear it', async () => {
  const fixture = moved();
  await announceMove(fixture.context, fixture.schedules);
  expect(fixture.sent).toEqual([
    {
      to: 'macro|owner@example.com',
      text: expect.stringContaining(
        `behavior/index.ts; they're in commit ${record.from}`
      ),
    },
  ]);
  const [wake] = await fixture.schedules.list();
  expect(wake?.name).toBe(movedWake);
  expect(JSON.stringify(wake?.schedule.data)).toContain('weather');

  await announceMove(fixture.context, fixture.schedules);
  expect(fixture.sent).toHaveLength(1);
});

test('a message that cannot be sent is logged and tried again at the next start', async () => {
  let failing = true;
  const fixture = moved({
    send: async () => {
      if (failing) throw new Error('offline');
    },
  });
  await announceMove(fixture.context, fixture.schedules);
  expect(fixture.sent).toEqual([]);
  expect(fixture.logged).toEqual([
    { op: 'announce', outcome: 'failed', error: 'Error' },
  ]);
  failing = false;
  await announceMove(fixture.context, fixture.schedules);
  expect(fixture.sent).toHaveLength(1);
});

test('a marker that cannot be written is logged and does not stop the start', async () => {
  const fixture = moved();
  const disk = {
    ...fixture.context.disk,
    write: async () => {
      throw new Error('read-only');
    },
  };
  await announceMove({ ...fixture.context, disk }, fixture.schedules);
  expect(fixture.sent).toHaveLength(1);
  expect(fixture.logged).toEqual([
    { op: 'announce', outcome: 'marker failed', error: 'Error' },
  ]);
});
