import { expect, test } from 'bun:test';
import type { Trace } from '../../../agent/claude.ts';
import { memoryDisk } from '../../../context/test/fakes.ts';
import { jobOf, prefix } from '../../later/index.ts';
import { deliverNotes, renderNotes } from '../deliver.ts';
import { notes } from '../notes.ts';
import { runningWakes } from '../running.ts';

const join = (...parts: readonly string[]) => parts.join('/');
const wakeId = '0190e3b0-0000-7000-8000-000000000001';

const clockAt = (iso: string) => {
  let now = Temporal.Instant.from(iso);
  return {
    clock: { now: () => now, sleep: async () => {} },
    advance: (ms: number) => {
      now = now.add({ milliseconds: ms });
    },
  };
};

const store = () => {
  const disk = memoryDisk();
  const time = clockAt('2026-12-01T10:00:00Z');
  let next = 0;
  const left = notes({
    disk,
    join,
    directory: '/run/steer/notes',
    orphaned: '/run/steer/orphaned',
    clock: time.clock,
    id: () => `note-${String(++next).padStart(2, '0')}`,
  });
  return { disk, time, left };
};

test('a note is taken once, oldest first, by whichever taker asks first', async () => {
  const { left, time } = store();
  await left.add(wakeId, { kind: 'message', text: 'use the work email' });
  time.advance(1000);
  await left.add(wakeId, { kind: 'computer', text: 'your owner drove' });
  const [first, second] = await Promise.all([
    left.take(wakeId),
    left.take(wakeId),
  ]);
  // Between them, each note exactly once.
  const all = [...first, ...second];
  expect(all.map(({ id }) => id).sort()).toEqual(['note-01', 'note-02']);
  expect(await left.take(wakeId)).toEqual([]);
});

test('notes come oldest first', async () => {
  const { left, time } = store();
  await left.add(wakeId, { kind: 'message', text: 'use the work email' });
  time.advance(1000);
  await left.add(wakeId, { kind: 'computer', text: 'your owner drove' });
  expect((await left.take(wakeId)).map(({ text }) => text)).toEqual([
    'use the work email',
    'your owner drove',
  ]);
});

test('a note waits until it is taken; one its wake ended without is set aside, and claimed once', async () => {
  const { left } = store();
  const note = await left.add(wakeId, { kind: 'message', text: 'stop' });
  expect(await left.status(wakeId, note.id)).toBe('waiting');
  await left.take(wakeId);
  expect(await left.status(wakeId, note.id)).toBe('taken');
  const late = await left.add(wakeId, { kind: 'message', text: 'again' });
  expect(await left.orphan(wakeId)).toBe(1);
  expect(await left.take(wakeId)).toEqual([]);
  expect(await left.status(wakeId, late.id)).toBe('orphaned');
  expect(await left.claimOrphan(wakeId, late.id)).toBe(true);
  expect(await left.claimOrphan(wakeId, late.id)).toBe(false);
  expect(await left.status(wakeId, late.id)).toBe('taken');
});

test("a wake's orphans are taken together, and a restart forgets every note", async () => {
  const { left } = store();
  await left.add(wakeId, { kind: 'message', text: 'one' });
  await left.add(wakeId, { kind: 'computer', text: 'two' });
  await left.orphan(wakeId);
  expect((await left.orphans(wakeId)).map(({ text }) => text)).toEqual([
    'one',
    'two',
  ]);
  await left.add(wakeId, { kind: 'message', text: 'three' });
  await left.add('0190e3b0-0000-7000-8000-000000000009', {
    kind: 'message',
    text: 'four',
  });
  await left.orphan('0190e3b0-0000-7000-8000-000000000009');
  expect(await left.reset()).toBe(2);
  expect(await left.take(wakeId)).toEqual([]);
  expect(await left.orphans('0190e3b0-0000-7000-8000-000000000009')).toEqual(
    []
  );
});

test('an id that looks like a path is refused', async () => {
  const { left } = store();
  await expect(
    left.add('../escape', { kind: 'message', text: 'x' })
  ).rejects.toThrow('wakeId: not an id');
});

test('a wake is shown its notes as one text, in the trace of whoever left the first', async () => {
  const { left, time } = store();
  await left.add(wakeId, {
    kind: 'message',
    text: 'A message about this task arrived.',
    traceparent: '00-0123456789abcdef0123456789abcdef-0123456789abcdef-01',
  });
  time.advance(2500);
  const spans: {
    name: string;
    parent: string | undefined;
    fields: Record<string, unknown>;
  }[] = [];
  const trace: Trace = (name, run, parent) => {
    const span = { name, parent, fields: {} as Record<string, unknown> };
    spans.push(span);
    return run({
      set: (key, value) => {
        span.fields[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  const deliver = deliverNotes({ notes: left, clock: time.clock, trace });
  const shown = await deliver(wakeId, 'hook');
  expect(shown?.text).toBe(renderNotes(shown?.notes ?? []));
  expect(shown?.text).toContain('A message about this task arrived.');
  expect(spans).toEqual([
    {
      name: 'agent.note.deliver',
      parent: '00-0123456789abcdef0123456789abcdef-0123456789abcdef-01',
      fields: {
        'agent.wake_id': wakeId,
        'agent.note.count': 1,
        'agent.note.path': 'hook',
        'agent.note.kinds': 'message',
        'agent.note.wait_ms': 2500,
      },
    },
  ]);
  // Nothing left: no span for a tool call with nothing to show.
  expect(await deliver(wakeId, 'hook')).toBeUndefined();
  expect(spans).toHaveLength(1);
});

test('the running wakes are on disk, and a job is found by its task', async () => {
  const running = runningWakes({
    disk: memoryDisk(),
    join,
    directory: '/run/steer/running',
  });
  await running.started({
    wakeId,
    event: 'schedules',
    startedAt: '2026-12-01T10:00:00Z',
    job: { taskId: 'later-1', label: 'sign up', channelId: 'c', root: 'r' },
  });
  await running.started({
    wakeId: '0190e3b0-0000-7000-8000-000000000002',
    event: 'conversations',
    startedAt: '2026-12-01T10:00:01Z',
  });
  expect((await running.all()).map(({ event }) => event)).toEqual([
    'schedules',
    'conversations',
  ]);
  expect((await running.job('later-1'))?.wakeId).toBe(wakeId);
  await running.ended(wakeId);
  expect(await running.job('later-1')).toBeUndefined();
  expect(await running.reset()).toBe(1);
  expect(await running.all()).toEqual([]);
});

test("a task's run knows its job from the firing, and any other wake has none", () => {
  const data = {
    wake: 'Do it.',
    job: { label: 'sign up', channelId: 'c1', root: 'm1' },
  };
  expect(
    jobOf({ name: 'schedules', payload: { name: `${prefix}1`, due: '', data } })
  ).toEqual({
    taskId: `${prefix}1`,
    label: 'sign up',
    channelId: 'c1',
    root: 'm1',
  });
  // Handed over before jobs were recorded: named by its schedule.
  expect(
    jobOf({ name: 'schedules', payload: { name: `${prefix}old`, due: '' } })
  ).toEqual({ taskId: `${prefix}old`, label: `${prefix}old` });
  expect(
    jobOf({ name: 'schedules', payload: { name: 'heartbeat', due: '' } })
  ).toBeUndefined();
  expect(jobOf({ name: 'conversations', payload: {} })).toBeUndefined();
});
