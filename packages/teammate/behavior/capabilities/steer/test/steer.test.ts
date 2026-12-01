import { expect, test } from 'bun:test';
import { invoke } from '../../../../test/invoke.ts';
import { memoryDisk } from '../../../context/test/fakes.ts';
import type { SteerPorts } from '../context.ts';
import { deliverNotes } from '../deliver.ts';
import {
  checkMessages,
  jobsSection,
  runningJobs,
  steerJob,
  steerModule,
} from '../index.ts';
import { notes } from '../notes.ts';
import { runningWakes } from '../running.ts';

const join = (...parts: readonly string[]) => parts.join('/');
const jobWake = '0190e3b0-0000-7000-8000-00000000000a';
const scriptWake = '0190e3b0-0000-7000-8000-00000000000b';
const clock = {
  now: () => Temporal.Instant.from('2026-12-01T10:00:00Z'),
  sleep: async () => {},
};

const ports = (wakeId: string | undefined): SteerPorts => {
  const disk = memoryDisk();
  let next = 0;
  const left = notes({
    disk,
    join,
    directory: '/run/notes',
    clock,
    id: () => `note-${++next}`,
  });
  return {
    notes: left,
    running: runningWakes({ disk, join, directory: '/run/running' }),
    deliver: deliverNotes({ notes: left, clock }),
    wakeId: () => wakeId,
  };
};

test('a message passed on to a running task reaches its run once, and a task not running says so', async () => {
  const steer = ports(scriptWake);
  await steer.running.started({
    wakeId: jobWake,
    event: 'schedules',
    startedAt: '2026-12-01T09:59:00Z',
    job: { taskId: 'later-1', label: 'sign up for Slack' },
  });
  expect(await steerJob({ steer }, { taskId: 'later-2', text: 'x' })).toEqual({
    running: false,
  });
  const passed = await steerJob(
    { steer },
    { taskId: 'later-1', text: 'Wolf: "use the work email instead"' }
  );
  expect(passed).toEqual({ running: true, noteId: 'note-1' });
  // The job's run sees it; the reply run's script has nothing of its own.
  expect(await checkMessages({ steer })).toBe('No new messages.');
  const shown = await steer.deliver(jobWake, 'hook');
  expect(shown?.text).toContain('use the work email instead');
  expect(await steer.deliver(jobWake, 'hook')).toBeUndefined();
});

test('a script reads the messages of the run it belongs to, and only a run has any', async () => {
  const steer = ports(jobWake);
  await steer.notes.add(jobWake, {
    kind: 'message',
    text: 'stop after this page',
  });
  expect(await checkMessages({ steer })).toContain('stop after this page');
  expect(await checkMessages({ steer })).toBe('No new messages.');
  await expect(checkMessages({ steer: ports(undefined) })).rejects.toThrow(
    'only a script a run started'
  );
});

test('running tasks are listed, and other runs are not', async () => {
  const steer = ports(undefined);
  expect(await runningJobs({ steer })).toBe('None.');
  await steer.running.started({
    wakeId: jobWake,
    event: 'schedules',
    startedAt: '2026-12-01T09:59:00Z',
    job: { taskId: 'later-1', label: 'sign up for Slack' },
  });
  await steer.running.started({
    wakeId: scriptWake,
    event: 'conversations',
    startedAt: '2026-12-01T10:00:00Z',
  });
  expect(await runningJobs({ steer })).toBe(
    jsonless(jobsSection(await steer.running.all()))
  );
  expect(await runningJobs({ steer })).toContain(
    '- later-1: sign up for Slack (running since 2026-12-01T09:59:00Z)'
  );
});

test('steerJob refuses an empty task or message, from the command line too', async () => {
  const steer = ports(undefined);
  expect(
    await invoke(steerModule, 'steerJob', { steer }, { taskId: '', text: 'x' })
  ).toEqual({
    kind: 'failed',
    error: expect.stringContaining('taskId: empty'),
  });
  expect(
    await invoke(
      steerModule,
      'steerJob',
      { steer },
      { taskId: 'later-1', text: ' ' }
    )
  ).toEqual({ kind: 'failed', error: expect.stringContaining('text: empty') });
  expect(
    (await invoke(steerModule, 'steerJob', { steer }, { taskId: 'later-1' }))
      .kind
  ).toBe('invalid');
});

const jsonless = (text: string | undefined): string => text ?? 'None.';
