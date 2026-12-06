import { expect, test } from 'bun:test';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import { fileCreditsTold } from '../../../agent/budget.ts';
import { filePausedReplies } from '../../../agent/paused.ts';
import {
  fileRestoredCursor,
  type RestoredAnswer,
  restoredSource,
  type UsageRestored,
} from '../../../agent/restored.ts';
import { type Body, textOf } from '../../../capabilities/chat/macro.ts';
import { claim, created, paused } from '../../../capabilities/jobs/digest.ts';
import { jobStore } from '../../../capabilities/jobs/store.ts';
import { requestKey } from '../../../capabilities/steer/context.ts';
import { notes } from '../../../capabilities/steer/notes.ts';
import { runningWakes } from '../../../capabilities/steer/running.ts';
import type { Answer } from '../../../context/harness.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { pool } from '../later.ts';
import { restore, restoredLine } from '../restored.ts';

const start = '2026-12-02T10:00:00Z';
const bucket = 'run/budget';
const day = Temporal.PlainDate.from('2026-12-02');

const restoredAt = (iso: string): UsageRestored => ({
  id: '00000000-0000-4000-8000-000000000001',
  restoredAt: iso,
  reason: 'credits_added',
  remaining: { minor: 1250, currency: 'USD' },
});

const rig = (options: { readonly failSends?: number } = {}) => {
  const clock = fixedClock(start);
  const disk = memoryDisk();
  const jobs = jobStore({
    disk,
    join,
    directory: '.jobs',
    locks: 'run/jobs',
    lock: async () => ({ release: () => {} }),
  });
  const replies = filePausedReplies({ disk, join, directory: bucket });
  const told = fileCreditsTold({ disk, join, directory: bucket });
  const cursor = fileRestoredCursor({ disk, join, directory: bucket });
  const sent: { channelId: string; root?: string; text: string }[] = [];
  let failures = options.failSends ?? 0;
  const posted = async (line: {
    channelId: string;
    root?: string;
    text: string;
  }) => {
    if (failures > 0) {
      failures -= 1;
      throw new Error('503');
    }
    sent.push(line);
    return { channelId: line.channelId, messageId: `m${sent.length}` };
  };
  const logged: object[] = [];
  const spans: Record<string, unknown>[] = [];
  const context = {
    jobs,
    clock,
    post: async () => ({ messageId: 'p' }),
    schedules: scheduler({ store: memoryStore(), clock, tz: 'UTC' }),
    trace: async <Value>(
      name: string,
      run: (span: {
        set: (key: string, value: unknown) => void;
        traceparent: () => undefined;
      }) => Promise<Value>
    ): Promise<Value> => {
      const span: Record<string, unknown> = { name };
      spans.push(span);
      return run({
        set: (key, value) => {
          span[key] = value;
        },
        traceparent: () => undefined,
      });
    },
    log: {
      event: async (_stream: string, entry: object) => void logged.push(entry),
    },
    commits: { soon: () => {} },
    boot: { bootId: 'boot-1' },
    // A look at the queue is under way, so the kick runs nothing here.
    pool: { ...pool(1), picking: true },
    holds: async () => undefined,
    status: { signal: () => undefined, jobEnded: () => undefined },
    logCancelled: async () => undefined,
    steer: {
      running: runningWakes({
        disk,
        join,
        directory: 'run/steer/running',
        requestKey,
      }),
      notes: notes({
        disk,
        join,
        directory: 'run/steer/notes',
        orphaned: 'run/steer/orphaned',
        clock,
        id: () => 'n1',
      }),
    },
    work: {
      start: async () => {
        throw new Error('no job starts here');
      },
    },
    seen: new Map<string, string>(),
    tasks: {
      create: async () => 't',
      setStatus: async () => {},
      setPriority: async () => {},
      priority: async () => undefined,
      comment: async () => {},
      startTimer: async () => {},
      stopTimer: async () => 'none' as const,
    },
    synced: new Map(),
    timing: new Map(),
    wake: async () => ({ kind: 'done' as const, reply: 'ok' }),
    restores: { count: 0 },
    config: { owner: 'owner-1' },
    restoring: {
      replies,
      credits: told,
      cursor,
      chat: {
        send: (channelId: string, text: Body) =>
          posted({ channelId, text: textOf(text) }),
        reply: (channelId: string, root: string, text: Body) =>
          posted({ channelId, root, text: textOf(text) }),
        dm: (userId: string, text: Body) =>
          posted({ channelId: `dm:${userId}`, text: textOf(text) }),
      },
    },
  };
  /** A job paused for credits at `at`. */
  const pausedJob = async (id: string, at: Temporal.Instant) => {
    const job = claim(
      created({
        id,
        label: `job ${id}`,
        request: `do ${id}`,
        now: Temporal.Instant.from(start),
      }),
      'boot-1',
      at
    );
    await jobs.change(id, () => paused(job, at));
  };
  return {
    context,
    pausedJob,
    replies,
    told,
    cursor,
    sent,
    logged,
    spans,
  };
};

const at = (minutes: number): Temporal.Instant =>
  Temporal.Instant.from(start).add({ minutes });

test('credits back: every paused job requeues, each told conversation hears it once, the owner hears why', async () => {
  const r = rig();
  await r.pausedJob('a', at(1));
  // Paused after the event's time too: a stale event still frees it, and a
  // job still out of credits is only refused once more.
  await r.pausedJob('b', at(20));
  await r.replies.record('dm1', day, undefined);
  await r.replies.record('team', day, 'root-1');
  await r.told.write(at(5));

  const outcome = await restore(restoredAt(at(10).toString()), r.context);

  expect(outcome).toEqual({ resumed: 2, told: 2, owner: 'told', done: true });
  expect(r.context.restores.count).toBe(1);
  expect((await r.context.jobs.read('a'))?.status).toBe('queued');
  expect((await r.context.jobs.read('b'))?.status).toBe('queued');
  expect(r.sent).toEqual([
    {
      channelId: 'dm1',
      text: "I'm back: AI credits are available again. I'm picking this up now.",
    },
    {
      channelId: 'team',
      root: 'root-1',
      text: "I'm back: AI credits are available again. I'm picking this up now.",
    },
    {
      channelId: 'dm:owner-1',
      text: "AI credits were added, so I'm working again and picking up what I paused. $12.50 left.",
    },
  ]);
  expect(await r.replies.told()).toEqual([]);
  expect(await r.told.read()).toBeUndefined();
  expect(await r.cursor.read()).toBe(restoredAt('').id);
});

test('an owner never told credits ran out hears nothing', async () => {
  const r = rig();
  const outcome = await restore(restoredAt(at(10).toString()), r.context);
  expect(outcome).toEqual({
    resumed: 0,
    told: 0,
    owner: 'not_told_of_pause',
    done: true,
  });
  expect(r.sent).toEqual([]);
  expect(await r.cursor.read()).toBe(restoredAt('').id);
});

test('an owner told credits ran out after they came back hears nothing, and stays told', async () => {
  const r = rig();
  await r.told.write(at(30));
  const outcome = await restore(restoredAt(at(10).toString()), r.context);
  expect(outcome.owner).toBe('not_told_of_pause');
  expect(r.sent).toEqual([]);
  expect((await r.told.read())?.toString()).toBe(at(30).toString());
});

test('a line that fails keeps the cursor, and a retry tells only who was missed', async () => {
  const r = rig({ failSends: 1 });
  await r.replies.record('dm1', day, undefined);
  await r.replies.record('dm2', day, undefined);
  const event = restoredAt(at(10).toString());

  const first = await restore(event, r.context);
  expect(first.done).toBe(false);
  expect(first.told).toBe(1);
  expect(await r.cursor.read()).toBeUndefined();
  expect(r.logged).toEqual([
    { usage_restored: event.id, step: 'conversation', error: '503' },
  ]);

  const second = await restore(event, r.context);
  expect(second).toMatchObject({ told: 1, done: true });
  expect(r.sent.map(({ channelId }) => channelId).sort()).toEqual([
    'dm1',
    'dm2',
  ]);
  expect(await r.cursor.read()).toBe(event.id);
});

test('the owner line names each reason', () => {
  expect(restoredLine({ reason: 'allowance_reset', remaining: null })).toBe(
    "My AI allowance reset for the new period, so I'm working again and picking up what I paused."
  );
  expect(restoredLine({ reason: 'month_rolled_over', remaining: null })).toBe(
    "A new month's AI allowance started, so I'm working again and picking up what I paused."
  );
});

test('the source and the handler together: a failed event is read again from its cursor, then the next', async () => {
  const r = rig({ failSends: 1 });
  await r.replies.record('dm1', day, undefined);
  const first = { ...restoredAt(at(10).toString()) };
  const second = {
    ...restoredAt(at(20).toString()),
    id: '00000000-0000-4000-8000-000000000002',
  };
  const asked: (string | undefined)[] = [];
  const answers: Answer<RestoredAnswer>[] = [
    { outcome: 'answered', value: { events: [first, second] } },
    { outcome: 'answered', value: { events: [first, second] } },
  ];
  const events = restoredSource({
    read: async (after) => {
      asked.push(after);
      return answers.shift() ?? { outcome: 'answered', value: { events: [] } };
    },
    cursor: r.cursor,
    held: async () => true,
    // Each minute passes at once: the reads are scripted.
    sleep: async () => undefined,
    log: async () => undefined,
  })[Symbol.asyncIterator]();

  // The first event's line fails: its cursor stays, so the second waits.
  const one = await events.next();
  expect((await restore(one.value, r.context)).done).toBe(false);
  const retried = await events.next();
  expect(retried.value).toEqual(first);
  expect((await restore(retried.value, r.context)).done).toBe(true);
  // Now the second, from the same read.
  const two = await events.next();
  expect(two.value).toEqual(second);
  expect((await restore(two.value, r.context)).done).toBe(true);
  expect(await r.cursor.read()).toBe(second.id);
  expect(asked).toEqual([undefined, undefined]);
  expect(r.sent.map(({ channelId }) => channelId)).toEqual(['dm1']);
});
