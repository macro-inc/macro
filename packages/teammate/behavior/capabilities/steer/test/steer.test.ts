import { expect, test } from 'bun:test';
import { invoke } from '../../../../test/invoke.ts';
import { wakeStops } from '../../../agent/wake.ts';
import { memoryDisk } from '../../../context/test/fakes.ts';
import { requestKey, type SteerPorts } from '../context.ts';
import { deliverNotes } from '../deliver.ts';
import {
  checkMessages,
  jobsSection,
  orphanedWork,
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
    orphaned: '/run/orphaned',
    clock,
    id: () => `note-${++next}`,
  });
  const running = runningWakes({
    disk,
    join,
    directory: '/run/running',
    requestKey,
  });
  return {
    notes: left,
    running,
    deliver: deliverNotes({ notes: left, running, clock }),
    stops: wakeStops(),
    wakeId: () => wakeId,
  };
};

test('a message passed on to a running task reaches its run once, and a task not running says so', async () => {
  const steer = ports(scriptWake);
  await steer.running.started({
    wakeId: jobWake,
    event: 'digests',
    startedAt: '2026-12-01T09:59:00Z',
    job: { taskId: 'later-1', label: 'sign up for Slack', channelId: 'c1' },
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
  await steer.running.started({
    wakeId: jobWake,
    event: 'digests',
    startedAt: '2026-12-01T09:59:00Z',
    job: { taskId: 'later-1', label: 'sign up for Slack', channelId: 'c1' },
  });
  await steer.notes.add('later-1', {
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
    event: 'digests',
    startedAt: '2026-12-01T09:59:00Z',
    job: { taskId: 'later-1', label: 'sign up for Slack', channelId: 'c1' },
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

test('messages a job finished without reading are answered by a run of their own where it reported', async () => {
  const { answerOrphans } = await import('../../../events/handlers/steer.ts');
  const steer = ports(undefined);
  const job = {
    taskId: 'later-1',
    label: 'sign up',
    channelId: 'c1',
    root: 'm1',
  };
  await steer.notes.add('later-1', {
    kind: 'message',
    text: 'use the work email',
  });
  await steer.notes.add('later-1', { kind: 'computer', text: 'screen back' });
  const started: unknown[] = [];
  const context = {
    steer,
    work: {
      start: async (asked: unknown) => {
        started.push(asked);
        return { id: 'later-2', ack: 'none' as const };
      },
    },
    log: { event: async () => {} },
    trace: <Value>(
      _name: string,
      run: (span: {
        set: () => void;
        traceparent: () => undefined;
      }) => Promise<Value>
    ) => run({ set: () => {}, traceparent: () => undefined }),
  };
  await answerOrphans(job, context);
  expect(started).toEqual([
    {
      ...orphanedWork(job, [
        { id: 'note-1', kind: 'message', at: '', text: 'use the work email' },
      ]),
      channelId: 'c1',
      root: 'm1',
      internal: true,
    },
  ]);
  // Answered once: nothing left for a second end.
  await answerOrphans(job, context);
  expect(started).toHaveLength(1);
});

test('a task that reports back nowhere is not passed messages: the reply run answers itself', async () => {
  const steer = ports(undefined);
  await steer.running.started({
    wakeId: jobWake,
    event: 'digests',
    startedAt: '2026-12-01T09:59:00Z',
    job: { taskId: 'later-9', label: 'tidy notes' },
  });
  expect(
    await steerJob({ steer }, { taskId: 'later-9', text: 'Ada: "stop"' })
  ).toEqual({ running: false });
  expect(await steer.notes.take('later-9')).toEqual([]);
});

test('messages a finished job left go back if the job answering them cannot be saved', async () => {
  const { answerOrphans } = await import('../../../events/handlers/steer.ts');
  const steer = ports(undefined);
  await steer.notes.add('later-1', {
    kind: 'message',
    text: 'use the work email',
  });
  const context = {
    steer,
    work: {
      start: async () => {
        throw new Error('disk full');
      },
    },
    log: { event: async () => {} },
    trace: <Value>(
      _name: string,
      run: (span: {
        set: () => void;
        traceparent: () => undefined;
      }) => Promise<Value>
    ) => run({ set: () => {}, traceparent: () => undefined }),
  };
  const job = { taskId: 'later-1', label: 'sign up', channelId: 'c1' };
  await expect(answerOrphans(job, context)).rejects.toThrow('disk full');
  expect(
    (await steer.notes.orphans('later-1')).map(({ text }) => text)
  ).toEqual(['use the work email']);
});
