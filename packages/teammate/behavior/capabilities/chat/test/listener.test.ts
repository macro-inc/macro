import { expect, test } from 'bun:test';
import type { Fired, Schedules } from '@macro-inc/muppet/utilities/schedules';
import { passthrough } from '../../../agent/trace.ts';
import { batches } from '../../../context/stream.ts';
import { join, memoryDisk } from '../../../context/test/fakes.ts';
import {
  fallBack,
  type Listening,
  listen,
} from '../../../events/handlers/chat.ts';
import { conversations } from '../../../events/sources/chat.ts';
import { notes } from '../../steer/notes.ts';
import type { Running } from '../../steer/running.ts';
import type { Entry, Queued } from '../entry.ts';
import { history as diskHistory } from '../history.ts';

const screen = {
  threshold: 0.6,
  questions: { addressed_to_me: 'Is the new message for the assistant?' },
};

const entry: Entry = {
  id: 'm1',
  root: 'm1',
  thread: null,
  dm: true,
  from: 'Ada',
  sender_id: 'macro|ada@example.com',
  at: '2026-11-19T12:00:00Z',
  text: 'are you there?',
};
const dm = { channelId: 'dm1', channel: 'Ada', entry, mentions: [] };

/** The listener over a real history on a memory disk, noting the order of its writes. */
const listening = (running: readonly Running[] = []) => {
  const history = diskHistory({
    directory: 'private/history',
    queue: 'run/queue',
    join,
    disk: memoryDisk(),
  });
  const writes: string[] = [];
  const pushed: Queued[] = [];
  let made = 0;
  const left = notes({
    disk: memoryDisk(),
    join,
    directory: 'run/steer/notes',
    orphaned: 'run/steer/orphaned',
    clock: {
      now: () => Temporal.Instant.from('2026-11-19T12:00:00Z'),
      sleep: async () => {},
    },
    id: () => `note-${++made}`,
  });
  // The fallback's check: set by the listener, fired by the test.
  const checks: Fired[] = [];
  const removed: string[] = [];
  const schedules: Pick<Schedules, 'set' | 'remove'> = {
    set: async (name, schedule) => {
      checks.push({
        name,
        due: 'at' in schedule ? schedule.at : '',
        data: schedule.data,
      });
      return { kind: 'unknown', name };
    },
    remove: async (name) => {
      removed.push(name);
      return { kind: 'removed', name };
    },
  };
  const context: Listening = {
    chat: {
      me: async () => 'macro|agent@example.com',
      decide: async () => {
        throw new Error('a DM needs no screen');
      },
    },
    history: {
      recorded: history.recorded,
      recent: history.recent,
      record: async (channelId, recorded) => {
        writes.push('record');
        await history.record(channelId, recorded);
      },
      wait: async (message) => {
        writes.push('wait');
        return history.wait(message);
      },
      answered: history.answered,
      waiting: history.waiting,
    },
    waiting: { push: (_channelId, message) => void pushed.push(message) },
    log: { event: async () => undefined },
    relevanceScreen: async () => screen,
    trace: passthrough,
    config: { identity: { name: 'Pip' } },
    steer: {
      running: { all: async () => running },
      notes: left,
    },
    clock: { now: () => Temporal.Instant.from('2026-11-19T12:00:00Z') },
    schedules,
  };
  /** The check fires, its wait up. */
  const fire = async () => {
    const check = checks.shift();
    if (check === undefined) throw new Error('no check was set');
    await fallBack(check, context);
  };
  return { context, history, writes, pushed, left, fire, checks, removed };
};

test('a message for the agent is queued before it is recorded, then waits for a reply', async () => {
  const { context, writes, pushed } = listening();

  await listen(dm, context);

  expect(writes).toEqual(['wait', 'record']);
  expect(pushed.map(({ id }) => id)).toEqual(['m1']);
});

test('a message already recorded is not judged or queued again', async () => {
  const { context, writes, pushed } = listening();
  await listen(dm, context);
  writes.length = 0;

  await listen(dm, context);

  expect(writes).toEqual([]);
  expect(pushed).toHaveLength(1);
});

test('a message restored from the queue is recorded, so its redelivery is not answered twice', async () => {
  const { context, history, pushed } = listening();
  // Queued, then the process stopped before it was recorded.
  await history.wait({
    ...entry,
    channel_id: 'dm1',
    channel: 'Ada',
    mentioned: false,
    p: { addressed: 1 },
  });

  const reader = conversations({ waiting: batches<Queued>(), history })[
    Symbol.asyncIterator
  ]();
  const restored = await reader.next();
  expect(restored.done).toBe(false);
  if (restored.done) return;
  expect(restored.value.messages.map(({ id }) => id)).toEqual(['m1']);
  // It is answered, which takes it off the queue; then the replay brings it
  // again: already recorded, so it is left alone.
  await history.answered('dm1', ['m1']);
  await listen(dm, context);
  expect(pushed).toEqual([]);
});

test("a queued message carries its screen span's trace context, so its reply joins that trace", async () => {
  const { context, pushed } = listening();
  const traceparent = `00-${'1'.repeat(32)}-${'2'.repeat(16)}-01`;

  await listen(dm, {
    ...context,
    trace: (_name, run) =>
      run({ set: () => undefined, traceparent: () => traceparent }),
  });

  expect(pushed.map((message) => message.traceparent)).toEqual([traceparent]);
});

test('without telemetry a queued message carries no trace context', async () => {
  const { context, pushed } = listening();
  await listen(dm, context);
  expect(pushed[0]).not.toHaveProperty('traceparent');
});

const inThread: Entry = {
  id: 'm9',
  root: 'm5',
  thread: 'm5',
  dm: false,
  from: 'Ada',
  sender_id: 'macro|ada@example.com',
  at: '2026-11-19T12:00:00Z',
  text: '@Pip use the work email instead',
};
const jobId = 'later-1';
const job: Running = {
  wakeId: '0190e3b0-0000-7000-8000-00000000000a',
  event: 'schedules',
  startedAt: '2026-11-19T11:59:00Z',
  job: { taskId: jobId, label: 'sign up', channelId: 'c1', root: 'm5' },
};
const threadMessage = {
  channelId: 'c1',
  channel: 'launch',
  entry: inThread,
  mentions: ['macro|agent@example.com'],
};

test("a message in a running task's thread is passed on to the task and waits in the queue, and no reply run starts", async () => {
  const { context, pushed, left, writes, history } = listening([job]);
  await listen(threadMessage, context);
  expect(pushed).toEqual([]);
  expect(writes).toEqual(['wait', 'record']);
  expect((await history.waiting()).map(({ id }) => id)).toEqual(['m9']);
  const [note] = await left.take(jobId);
  expect(note?.kind).toBe('message');
  expect(note?.text).toContain('use the work email instead');
});

test('a task that has not read the message in time gets a reply run that knows it was passed on', async () => {
  const { context, pushed, fire, checks } = listening([job]);
  await listen(threadMessage, context);
  expect(checks.map(({ name, due }) => ({ name, due }))).toEqual([
    { name: 'steer-fallback-note-1', due: '2026-11-19T12:01:00Z' },
  ]);
  await fire();
  expect(pushed.map(({ id, passed_to }) => ({ id, passed_to }))).toEqual([
    { id: 'm9', passed_to: 'later-1' },
  ]);
});

test('a task that read the message in time is left to answer it, and it leaves the queue', async () => {
  const { context, pushed, left, fire, history, removed } = listening([job]);
  await listen(threadMessage, context);
  await left.take(jobId);
  await fire();
  expect(removed).toEqual(['steer-fallback-note-1']);
  expect(pushed).toEqual([]);
  expect(await history.waiting()).toEqual([]);
});

test('a task that ended without reading it leaves it to a reply run, once', async () => {
  const { context, pushed, left, fire } = listening([job]);
  await listen(threadMessage, context);
  await left.orphan(jobId);
  await fire();
  expect(pushed.map(({ id, passed_to }) => ({ id, passed_to }))).toEqual([
    { id: 'm9', passed_to: undefined },
  ]);
  expect(await left.orphans(jobId)).toEqual([]);
});

test("a message elsewhere, or a DM, is not a running task's even if the task reports there", async () => {
  const other = listening([job]);
  await listen(
    { ...threadMessage, entry: { ...inThread, thread: 'm7', root: 'm7' } },
    other.context
  );
  expect(await other.left.take(jobId)).toEqual([]);
  expect(other.pushed.map(({ id }) => id)).toEqual(['m9']);
  const direct = listening([
    { ...job, job: { taskId: 'later-1', label: 'sign up', channelId: 'dm1' } },
  ]);
  await listen(dm, direct.context);
  expect(await direct.left.take(jobId)).toEqual([]);
  expect(direct.pushed.map(({ id }) => id)).toEqual(['m1']);
});

test('a passed-on message replayed before it was recorded is not passed on twice', async () => {
  const { context, left, checks } = listening([job]);
  const replaying = {
    ...context,
    history: { ...context.history, recorded: async () => false },
  };
  await listen(threadMessage, replaying);
  await listen(threadMessage, replaying);
  expect(await left.take(jobId)).toHaveLength(1);
  expect(checks).toHaveLength(1);
});
