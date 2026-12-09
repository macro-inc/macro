import { expect, test } from 'bun:test';
import type { Woke } from '@macro-inc/muppet/core/agent';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import type { TaskPriority } from '@macro-inc/sdk';
import { invoke } from '../../../../test/invoke.ts';
import type { TraceSpan } from '../../../agent/trace.ts';
import { cancelledWake, wakeStops } from '../../../agent/wake.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import {
  changesSince,
  checkQuiet,
  pool,
  recover,
  rescue,
  resumeOn,
  runNext,
  seedSynced,
  startUp,
  syncTasks,
} from '../../../events/handlers/later.ts';
import { receipts } from '../../chat/receipts.ts';
import type { Change } from '../../heartbeat/committer.ts';
import {
  cancelAsked,
  claim,
  type Digest,
  maxAttempts,
} from '../../jobs/digest.ts';
import { quietPrefix } from '../../jobs/names.ts';
import { quietText } from '../../jobs/reports.ts';
import { jobStore } from '../../jobs/store.ts';
import type { JobTasks, Synced } from '../../jobs/tasks.ts';
import { requestKey } from '../../steer/context.ts';
import { notes } from '../../steer/notes.ts';
import { type Job, runningWakes } from '../../steer/running.ts';
import {
  type CancelPorts,
  cancelHandler,
  cancelHere,
  cancelledLine,
  relayedCancel,
} from '../cancel.ts';
import { laterContext } from '../context.ts';
import {
  cancelJob,
  doLater,
  finishTask,
  later,
  laterModule,
  type Post,
  reportProgress,
  request,
  resumeJob,
  tellRunningTask,
} from '../index.ts';

const start = '2026-01-05T10:00:00Z';

/** Spans as plain records, so a test reads what was set on them. */
const spans = () => {
  const recorded: {
    name: string;
    parent?: string;
    attributes: Record<string, unknown>;
  }[] = [];
  const traceparent = `00-${'1'.repeat(32)}-${'2'.repeat(16)}-01`;
  return {
    recorded,
    traceparent,
    trace: async <Value>(
      name: string,
      run: (span: TraceSpan) => Promise<Value>,
      parent?: string
    ): Promise<Value> => {
      const span = {
        name,
        ...(parent === undefined ? {} : { parent }),
        attributes: {} as Record<string, unknown>,
      };
      recorded.push(span);
      return run({
        set: (key, value) => {
          span.attributes[key] = value;
        },
        traceparent: () => traceparent,
        fail: (category) => {
          span.attributes.failed = category;
        },
      });
    },
  };
};

/** Runs what is due, and waits until every run it started, and every run those started, has ended. */
const runAll = async (
  context: Parameters<typeof runNext>[0]
): Promise<void> => {
  await runNext(context);
  while (context.pool.running.size > 0 || context.pool.picking)
    await new Promise((resolve) => setTimeout(resolve, 1));
};

/** A lock that is always free: these tests run in one process. */
const freeLock = async () => ({ release: () => {} });

/** The later area over memory: real digests and schedules, a chat that notes what was posted, a committer that notes what it was asked. */
const area = (
  options: {
    readonly failPosts?: boolean;
    readonly wake?: (request: string) => Promise<Woke>;
    /** The pool's size: 1 unless said. */
    readonly pool?: number;
    /** Why no job may start, if something holds them. */
    readonly held?: string;
  } = {}
) => {
  const clock = fixedClock(start);
  const schedules = scheduler({ store: memoryStore(), clock, tz: 'UTC' });
  const disk = memoryDisk();
  const jobs = jobStore({
    disk,
    join,
    directory: '.jobs',
    locks: 'run/jobs',
    lock: freeLock,
  });
  const posted: {
    channelId: string;
    root?: string;
    text: string;
    /** What the job's digest said when the line went out: the ack must follow the save. */
    saved: readonly string[];
  }[] = [];
  const post: Post = async ({ channelId, root }, text) => {
    if (options.failPosts === true) throw new Error('403');
    const saved = (await jobs.list()).digests.map(({ id }) => id);
    posted.push({
      channelId,
      ...(root === undefined ? {} : { root }),
      text,
      saved,
    });
    return { messageId: `p${posted.length}` };
  };
  const traced = spans();
  let ids = 0;
  let noteIds = 0;
  /** What was done to Macro tasks, in order. */
  const taskCalls: string[] = [];
  let taskIds = 0;
  /** Each task's priority as Macro has it: set by the job, or by its owner in a test. */
  const taskPriorities = new Map<string, TaskPriority>();
  /** The teammate's timer starts and stops, and the task it runs on now. */
  const timerCalls: string[] = [];
  const timer: { on?: string } = {};
  const tasks: JobTasks = {
    create: async (name) => {
      taskCalls.push(`create ${name}`);
      return `t${++taskIds}`;
    },
    setStatus: async (taskId, status) =>
      void taskCalls.push(`${taskId} ${status}`),
    setPriority: async (taskId, priority) => {
      taskCalls.push(`${taskId} priority ${priority}`);
      taskPriorities.set(taskId, priority);
    },
    priority: async (taskId) => taskPriorities.get(taskId),
    comment: async (taskId, text) =>
      void taskCalls.push(`${taskId} comment ${text}`),
    // One timer, as Macro keeps one per person: starting stops the last.
    startTimer: async (taskId) => {
      timerCalls.push(`start ${taskId}`);
      timer.on = taskId;
    },
    stopTimer: async (taskId) => {
      if (timer.on === undefined) return 'none';
      if (taskId !== undefined && timer.on !== taskId) return 'other';
      timerCalls.push(`stop ${timer.on}`);
      timer.on = undefined;
      return 'stopped';
    },
  };
  const work = later({
    jobs,
    clock,
    id: () => `j${++ids}`,
    post,
    trace: traced.trace,
    tasks,
  });
  const asked: Change[] = [];
  const logged: object[] = [];
  const woken: string[] = [];
  const cancelLines: string[] = [];
  return {
    clock,
    schedules,
    disk,
    jobs,
    post,
    posted,
    work,
    spans: traced,
    commits: { soon: (change: Change) => void asked.push(change) },
    asked,
    boot: { bootId: 'boot-2' },
    agentBoot: async () => 'boot-2',
    pool: pool(options.pool ?? 1),
    holds: async () => options.held,
    seen: new Map<string, string>(),
    status: { signal: () => undefined, jobEnded: () => undefined },
    /** The work log's cancel lines, as the runner wrote them. */
    cancelLines,
    logCancelled: async (job: Digest) => {
      if (job.cancel !== undefined)
        cancelLines.push(cancelledLine(job.label, job.cancel));
    },
    tasks,
    taskCalls,
    taskPriorities,
    timerCalls,
    synced: new Map<string, Synced>(),
    timing: new Map<string, string>(),
    join,
    state: { run: (owner: string) => `run/${owner}` },
    log: {
      event: async (_stream: string, entry: object) => {
        logged.push(entry);
      },
    },
    logged,
    woken,
    wake: async (text: string): Promise<Woke> => {
      woken.push(text);
      return options.wake === undefined
        ? { kind: 'done', reply: 'ok' }
        : options.wake(text);
    },
    /** The stops its wakes register, as the Pi brain's do. */
    stops: wakeStops(),
    trace: traced.trace,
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
        id: () => `n${++noteIds}`,
      }),
    },
    restores: { count: 0 },
  };
};

const digestOf = async (
  context: ReturnType<typeof area>,
  id: string
): Promise<Digest> => {
  const digest = await context.jobs.read(id);
  if (digest === undefined) throw new Error(`no digest ${id}`);
  return digest;
};

test('a job is saved, and only then acknowledged where it was asked', async () => {
  const context = area();
  const handed = await context.work.start({
    task: 'Sign up for Slack.',
    label: 'sign up for Slack',
    channelId: 'dm1',
    ack: 'On it.',
  });
  expect(handed).toEqual({ id: 'j1', ack: 'posted' });
  expect(context.posted).toEqual([
    { channelId: 'dm1', text: 'On it.', saved: ['j1'] },
  ]);
  const digest = await digestOf(context, 'j1');
  expect(digest.status).toBe('queued');
  expect(digest.ack).toEqual({ status: 'posted', messageId: 'p1' });
  expect(digest.asker).toEqual({ channelId: 'dm1' });
  expect(digest.request).toBe(
    request({ task: 'Sign up for Slack.', label: 'x', channelId: 'dm1' }, 'j1')
  );
  // The hand-over's span is what every run of it joins.
  expect(digest.traceparent).toBe(context.spans.traceparent);
});

test('a job that cannot be saved is never acknowledged', async () => {
  const context = area();
  const work = later({
    ...context,
    id: () => 'j1',
    jobs: {
      ...context.jobs,
      change: async () => {
        throw new Error('disk full');
      },
    },
  });
  await expect(
    work.start({ task: 't', label: 'l', channelId: 'dm1', ack: 'On it.' })
  ).rejects.toThrow('disk full');
  expect(context.posted).toEqual([]);
});

test('an acknowledgement that cannot be posted still leaves the job queued, and says so', async () => {
  const context = area({ failPosts: true });
  const handed = await context.work.start({
    task: 't',
    label: 'l',
    channelId: 'dm1',
    ack: 'On it.',
  });
  expect(handed.ack).toBe('failed');
  const digest = await digestOf(context, 'j1');
  expect(digest.status).toBe('queued');
  expect(digest.ack).toEqual({ status: 'failed' });
});

test('a job for a conversation needs its acknowledgement; empty input hands nothing over', async () => {
  const context = area();
  for (const asked of [
    { task: ' ', label: 'x' },
    { task: 'x', label: '' },
    { task: 'x', label: 'y', channelId: 'c1' },
    { task: 'x', label: 'y', channelId: 'c1', ack: ' ' },
  ])
    expect((await invoke(laterModule, 'doLater', context, asked)).kind).toBe(
      'failed'
    );
  expect((await context.jobs.list()).digests).toEqual([]);
  expect(context.posted).toEqual([]);
});

test('a blocker is always posted, a milestone at most every ten minutes, and the final word exactly once', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'l',
    channelId: 'dm1',
    ack: 'On it.',
  });
  const report = (kind: 'milestone' | 'blocker', text: string) =>
    reportProgress(context, { taskId: 'j1', kind, text });
  expect(await report('milestone', 'opened the page')).toEqual({
    delivery: 'posted',
  });
  context.clock.advance(60_000);
  expect(await report('milestone', 'filled the form')).toEqual({
    delivery: 'coalesced',
  });
  expect(await report('blocker', 'What email?')).toEqual({
    delivery: 'posted',
  });
  expect(await report('blocker', 'What email?')).toEqual({
    delivery: 'coalesced',
  });
  expect(
    await finishTask(context, { taskId: 'j1', outcome: 'done', text: 'Done.' })
  ).toEqual({ delivery: 'posted' });
  await expect(
    finishTask(context, { taskId: 'j1', outcome: 'done', text: 'Again.' })
  ).rejects.toThrow('already finished');
  const digest = await digestOf(context, 'j1');
  expect(
    digest.reports.map(({ kind, delivery }) => [kind, delivery.status])
  ).toEqual([
    ['milestone', 'posted'],
    ['milestone', 'coalesced'],
    ['blocker', 'posted'],
    ['blocker', 'coalesced'],
    ['final', 'posted'],
  ]);
  // A blocker followed by a final word is past.
  expect(digest.blocker).toBeUndefined();
});

test('a line said for the running task is posted even right after a milestone, but never twice in a row; with no task running nobody is told', async () => {
  const context = area();
  expect(await tellRunningTask(context, 'Working on it.')).toEqual({
    delivery: 'none',
  });
  await context.work.start({
    task: 't',
    label: 'l',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.jobs.change('j1', (now) =>
    now === undefined ? undefined : claim(now, 'boot-2', context.clock.now())
  );
  expect(
    await reportProgress(context, {
      taskId: 'j1',
      kind: 'milestone',
      text: 'opened the page',
    })
  ).toEqual({ delivery: 'posted' });
  context.clock.advance(60_000);
  expect(
    await tellRunningTask(
      context,
      'Working through a human check on shop.example; this takes a few minutes.'
    )
  ).toEqual({ delivery: 'posted' });
  expect(
    await tellRunningTask(
      context,
      'Working through a human check on shop.example; this takes a few minutes.'
    )
  ).toEqual({ delivery: 'coalesced' });
  expect(
    context.posted.map(({ channelId, text }) => [channelId, text])
  ).toEqual([
    ['dm1', 'On it.'],
    ['dm1', 'opened the page'],
    [
      'dm1',
      'Working through a human check on shop.example; this takes a few minutes.',
    ],
  ]);
});

test('a run left running by an earlier boot is not told a line: a restart cut it off', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'l',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.jobs.change('j1', (now) =>
    now === undefined ? undefined : claim(now, 'boot-1', context.clock.now())
  );
  expect(
    await tellRunningTask(
      context,
      'Working through a human check on shop.example; this takes a few minutes.'
    )
  ).toEqual({ delivery: 'none' });
  expect(context.posted.map(({ text }) => text)).toEqual(['On it.']);
});

test('a report to a job that does not exist is refused', async () => {
  const context = area();
  await expect(
    reportProgress(context, { taskId: 'nope', kind: 'milestone', text: 'x' })
  ).rejects.toThrow('no task nope');
});

test('one job runs at a time, oldest first, and each run joins its hand-over trace', async () => {
  const order: string[] = [];
  let release: () => void = () => {};
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  const context = area({
    wake: async (text) => {
      order.push(text.includes('first') ? 'first' : 'second');
      if (order.length === 1) await gate;
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({ task: 'first', label: 'a' });
  context.clock.advance(1_000);
  await context.work.start({ task: 'second', label: 'b' });
  const running = runAll(context);
  // A second kick while the first job runs does nothing.
  await runNext(context);
  for (let round = 0; round < 50 && order.length === 0; round += 1)
    await new Promise((resolve) => setTimeout(resolve, 1));
  expect(order).toEqual(['first']);
  expect((await digestOf(context, 'j2')).status).toBe('queued');
  release();
  await running;
  expect(order).toEqual(['first', 'second']);
  const runs = context.spans.recorded.filter(
    ({ name }) => name === 'agent.task'
  );
  expect(runs.map(({ parent }) => parent)).toEqual([
    context.spans.traceparent,
    context.spans.traceparent,
  ]);
  expect(runs[1]?.attributes['agent.job.queue_depth']).toBe(1);
});

test("a job's wake is known by its request while it runs, so a message for the job reaches it; one it finished without reading is answered", async () => {
  const seen: unknown[] = [];
  const context = area({
    wake: async (text) => {
      seen.push((await context.steer.running.expected(text))?.taskId);
      // A message in the first job's thread arrives while it runs, and is never read.
      if (seen.length === 1)
        await context.steer.notes.add('j1', {
          kind: 'message',
          text: 'Ada: "use the work email"',
        });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 'sign up for Slack',
    label: 'sign up',
    channelId: 'c1',
    root: 'm1',
    ack: 'On it.',
  });
  await runAll(context);
  // Each run found its own job: the first, then the one answering for it.
  expect(seen).toEqual(['j1', 'j2']);
  // Its wake is over: nothing is filed under its request any more.
  expect(context.woken).toHaveLength(2);
  expect(await context.steer.running.expected(context.woken[0] ?? '')).toBe(
    undefined
  );
  // The unread message became a job of its own, answering in the thread.
  const answer = await digestOf(context, 'j2');
  expect(answer.label).toBe('answer messages for "sign up"');
  expect(answer.asker).toEqual({ channelId: 'c1', root: 'm1' });
});

test('a run that ends without its final word has one said for it', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'tidy up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  const digest = await digestOf(context, 'j1');
  expect(digest.status).toBe('failed');
  expect(digest.run?.outcome).toBe('failed');
  expect(context.posted.at(-1)?.text).toBe(
    `About "tidy up": I stopped before finishing, so it isn't done. Tell me if you'd like me to try again.`
  );
  expect(context.asked.at(-1)).toEqual({
    what: 'failed',
    job: 'tidy up',
    urgent: true,
  });
});

test('a run that ends on an open blocker waits for an answer, says nothing over it, and frees the slot', async () => {
  const context = area({
    wake: async (text) => {
      if (text.includes('first'))
        await reportProgress(context, {
          taskId: 'j1',
          kind: 'blocker',
          text: 'What email should I use?',
        });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 'first',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.work.start({ task: 'second', label: 'b' });
  await runAll(context);
  const blocked = await digestOf(context, 'j1');
  expect(blocked.status).toBe('blocked');
  expect(blocked.run?.fallback).toBeUndefined();
  expect(context.posted.map(({ text }) => text)).toEqual([
    'On it.',
    'What email should I use?',
  ]);
  // The slot went to the next job.
  expect((await digestOf(context, 'j2')).status).toBe('failed');
});

test("a person's reply in the blocker's thread resumes the job, which picks up with their answer", async () => {
  let runs = 0;
  const context = area({
    wake: async () => {
      runs += 1;
      if (runs === 1)
        await reportProgress(context, {
          taskId: 'j1',
          kind: 'blocker',
          text: 'What email should I use?',
        });
      else
        await finishTask(context, {
          taskId: 'j1',
          outcome: 'done',
          text: 'Signed up.',
        });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 't',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  const blockerId = (await digestOf(context, 'j1')).blocker?.messageId;
  expect(blockerId).toBe('p2');
  const resumedJob = await resumeOn(context, {
    channelId: 'dm1',
    entry: {
      id: 'm9',
      root: 'p2',
      thread: 'p2',
      dm: true,
      from: 'Ada',
      sender_id: 'u1',
      at: '2026-01-05T11:00:00Z',
      text: 'use ada@example.com',
    },
  });
  expect(resumedJob?.status).toBe('queued');
  await runAll(context);
  expect(context.woken[1]).toContain(
    'Your blocker was answered: read message m9 in channel dm1'
  );
  const done = await digestOf(context, 'j1');
  expect(done.status).toBe('done');
  expect(done.attempts).toBe(2);
  expect(
    context.spans.recorded.find(({ name }) => name === 'agent.job.resume')
      ?.attributes['agent.job.resume.match']
  ).toBe('thread');
});

/** A message at the top of the DM, which resumes the only job blocked there. */
const topLevel = (id: string, text: string, root: string | null = null) => ({
  channelId: 'dm1',
  entry: {
    id,
    root,
    thread: root,
    dm: true,
    from: 'Ada',
    sender_id: 'u1',
    at: '2026-01-05T11:00:00Z',
    text,
  },
});

const phoneWall = 'Google wants a phone number to finish my account.';

test('a message about something else resumes a blocked job, whose blocker said to still stand is not posted twice', async () => {
  let runs = 0;
  const context = area({
    wake: async () => {
      runs += 1;
      await reportProgress(context, {
        taskId: 'j1',
        kind: 'blocker',
        text: runs === 1 ? phoneWall : 'Still waiting on a phone number.',
        stillWaiting: runs > 1,
      });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 't',
    label: 'google',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  context.clock.advance(60_000);
  const resumedJob = await resumeOn(
    context,
    topLevel('m9', 'Sign up for Notion.')
  );
  expect(resumedJob?.status).toBe('queued');
  context.clock.advance(1_000);
  await runAll(context);
  expect(context.woken[1]).toContain('stillWaiting: true');
  expect(context.posted.map(({ text }) => text)).toEqual(['On it.', phoneWall]);
  const waiting = await digestOf(context, 'j1');
  expect(waiting.status).toBe('blocked');
  expect(waiting.blocker).toMatchObject({ text: phoneWall, messageId: 'p2' });
  expect(waiting.run?.fallback).toBeUndefined();
  expect(runs).toBe(2);
});

test("a reply in the old blocker's thread after a still-waiting run resumes the job", async () => {
  let runs = 0;
  const context = area({
    wake: async () => {
      runs += 1;
      if (runs === 3)
        await finishTask(context, {
          taskId: 'j1',
          outcome: 'done',
          text: 'Signed up.',
        });
      else
        await reportProgress(context, {
          taskId: 'j1',
          kind: 'blocker',
          text: phoneWall,
          stillWaiting: runs > 1,
        });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 't',
    label: 'google',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  context.clock.advance(60_000);
  await resumeOn(context, topLevel('m9', 'Sign up for Notion.'));
  context.clock.advance(1_000);
  await runAll(context);
  expect((await digestOf(context, 'j1')).status).toBe('blocked');
  context.clock.advance(60_000);
  const again = await resumeOn(context, topLevel('m10', 'use 555 0100', 'p2'));
  expect(again?.status).toBe('queued');
  context.clock.advance(1_000);
  await runAll(context);
  expect(context.woken[2]).toContain('read message m10');
  const done = await digestOf(context, 'j1');
  expect(done.status).toBe('done');
  expect(context.posted.map(({ text }) => text)).toEqual([
    'On it.',
    phoneWall,
    'Signed up.',
  ]);
});

test('an answer that comes while a still-waiting run is ending puts the job back in line', async () => {
  let runs = 0;
  const context = area({
    wake: async () => {
      runs += 1;
      if (runs === 3) {
        await finishTask(context, {
          taskId: 'j1',
          outcome: 'done',
          text: 'Signed up.',
        });
        return { kind: 'done', reply: 'ok' };
      }
      await reportProgress(context, {
        taskId: 'j1',
        kind: 'blocker',
        text: phoneWall,
        stillWaiting: runs > 1,
      });
      if (runs === 2) {
        // The owner answers in the blocker's thread while this run ends.
        context.clock.advance(1_000);
        await resumeOn(context, topLevel('m10', 'use 555 0100', 'p2'));
      }
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 't',
    label: 'google',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  context.clock.advance(60_000);
  await resumeOn(context, topLevel('m9', 'Sign up for Notion.'));
  context.clock.advance(1_000);
  await runAll(context);
  await runAll(context);
  expect(runs).toBe(3);
  expect((await digestOf(context, 'j1')).status).toBe('done');
  expect(context.posted.map(({ text }) => text)).toEqual([
    'On it.',
    phoneWall,
    'Signed up.',
  ]);
});

test('a run that waits on its own new blocker after an answer came while it ended goes back to that blocker, not an older one', async () => {
  let runs = 0;
  const context = area({
    wake: async () => {
      runs += 1;
      if (runs === 1)
        await reportProgress(context, {
          taskId: 'j1',
          kind: 'blocker',
          text: phoneWall,
        });
      if (runs === 2) {
        await reportProgress(context, {
          taskId: 'j1',
          kind: 'blocker',
          text: 'Google rejected that number.',
        });
        context.clock.advance(1_000);
        await resumeOn(context, topLevel('m10', 'Sign up for Notion.'));
      }
      if (runs === 3)
        await reportProgress(context, {
          taskId: 'j1',
          kind: 'blocker',
          text: 'Still stuck on the number.',
          stillWaiting: true,
        });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 't',
    label: 'google',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  context.clock.advance(60_000);
  await resumeOn(context, topLevel('m9', 'use 555 0100', 'p2'));
  context.clock.advance(1_000);
  await runAll(context);
  await runAll(context);
  expect(runs).toBe(3);
  const waiting = await digestOf(context, 'j1');
  expect(waiting.status).toBe('blocked');
  expect(waiting.blocker).toMatchObject({
    text: 'Google rejected that number.',
    messageId: 'p3',
  });
  expect(context.posted.map(({ text }) => text)).toEqual([
    'On it.',
    phoneWall,
    'Google rejected that number.',
  ]);
});

test('still waiting is ignored once the run reported something else: the blocker is posted', async () => {
  let runs = 0;
  const context = area({
    wake: async () => {
      runs += 1;
      if (runs > 1)
        await reportProgress(context, {
          taskId: 'j1',
          kind: 'milestone',
          text: 'Tried the number.',
        });
      await reportProgress(context, {
        taskId: 'j1',
        kind: 'blocker',
        text: runs === 1 ? phoneWall : 'Google rejected that number.',
        stillWaiting: runs > 1,
      });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 't',
    label: 'google',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  context.clock.advance(60_000);
  await resumeOn(context, topLevel('m9', 'use 555 0100', 'p2'));
  context.clock.advance(1_000);
  await runAll(context);
  expect(context.posted.map(({ text }) => text)).toEqual([
    'On it.',
    phoneWall,
    'Tried the number.',
    'Google rejected that number.',
  ]);
  expect((await digestOf(context, 'j1')).blocker?.text).toBe(
    'Google rejected that number.'
  );
});

test('an answer that did not get a job past its blocker is news: the same words are posted again', async () => {
  const context = area({
    wake: async () => {
      await reportProgress(context, {
        taskId: 'j1',
        kind: 'blocker',
        text: 'Google wants a phone number to finish my account.',
      });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 't',
    label: 'google',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  context.clock.advance(60_000);
  await resumeOn(context, {
    channelId: 'dm1',
    entry: {
      id: 'm9',
      root: 'p2',
      thread: 'p2',
      dm: true,
      from: 'Ada',
      sender_id: 'u1',
      at: '2026-01-05T11:00:00Z',
      text: 'use 555 0100',
    },
  });
  context.clock.advance(1_000);
  await runAll(context);
  expect(context.posted.map(({ text }) => text)).toEqual([
    'On it.',
    'Google wants a phone number to finish my account.',
    'Google wants a phone number to finish my account.',
  ]);
  expect((await digestOf(context, 'j1')).status).toBe('blocked');
});

test('with two jobs blocked in one conversation, the reply run resumes the one it names', async () => {
  const context = area({
    wake: async (text) => {
      const taskId = text.includes('first') ? 'j1' : 'j2';
      await reportProgress(context, {
        taskId,
        kind: 'blocker',
        text: `need ${taskId}`,
      });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 'first',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.work.start({
    task: 'second',
    label: 'b',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  const message = {
    channelId: 'dm1',
    entry: {
      id: 'm9',
      thread: null,
      dm: true,
      from: 'Ada',
      sender_id: 'u1',
      at: '2026-01-05T11:00:00Z',
      text: 'yes',
    },
  };
  expect(await resumeOn(context, message)).toBeUndefined();
  expect(await resumeJob(context, { taskId: 'j2', messageId: 'm9' })).toEqual({
    place: 1,
  });
  expect((await digestOf(context, 'j2')).status).toBe('queued');
  await expect(
    resumeJob(context, { taskId: 'j2', messageId: 'm9' })
  ).rejects.toThrow('is queued, not blocked');
});

test('a final word that did not get through is tried again as it was written', async () => {
  let failing = true;
  const context = area({
    wake: async () => {
      await finishTask(flakyContext, {
        taskId: 'j1',
        outcome: 'done',
        text: 'All set.',
      });
      failing = false;
      return { kind: 'done', reply: 'ok' };
    },
  });
  const post = context.post;
  const flaky: Post = async (where, text) => {
    if (failing) throw new Error('503');
    return post(where, text);
  };
  const flakyContext = { ...context, post: flaky };
  await later({ ...flakyContext, id: () => 'j1' }).start({
    task: 't',
    label: 'l',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(flakyContext);
  const digest = await digestOf(context, 'j1');
  expect(digest.reports.at(-1)?.delivery).toEqual({ status: 'failed' });
  expect(digest.run?.fallback).toEqual({ status: 'posted', messageId: 'p1' });
  expect(context.posted.map(({ text }) => text)).toEqual(['All set.']);
});

test('after a restart, a cut-off run goes back to its place in line, and one that has had its runs fails, saying so', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.work.start({
    task: 't',
    label: 'b',
    channelId: 'dm1',
    ack: 'On it.',
  });
  // a ran once before; b has had all its runs.
  await context.jobs.change('j1', (digest) =>
    digest === undefined
      ? undefined
      : claim(digest, 'boot-1', context.clock.now())
  );
  await context.jobs.change('j2', (digest) =>
    digest === undefined
      ? undefined
      : {
          ...claim(digest, 'boot-1', context.clock.now()),
          attempts: maxAttempts,
        }
  );
  expect(await recover(context, { bootId: 'boot-2' })).toBe(2);
  const a = await digestOf(context, 'j1');
  expect(a.status).toBe('queued');
  expect(a.run?.outcome).toBe('lost');
  const b = await digestOf(context, 'j2');
  expect(b.status).toBe('failed');
  expect(b.run?.fallback).toEqual({ status: 'posted', messageId: 'p3' });
  expect(context.posted.at(-1)?.text).toContain('I was restarted');
  await runAll(context);
  expect(context.woken[0]).toContain('The last run was cut off by a restart.');
});

test('a quiet run is told once it has shown nothing for ten minutes, then checked again; one that is over needs no check', async () => {
  let checks: readonly string[] = [];
  const context = area({
    wake: async () => {
      context.clock.advance(11 * 60_000);
      expect(await checkQuiet(context, `${quietPrefix}j1`)).toBe('quiet');
      checks = (await context.schedules.list()).map(({ name }) => name);
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 't',
    label: 'long',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  expect(checks).toEqual([`${quietPrefix}j1`]);
  expect(context.posted[1]?.text).toContain(`Still on "long"`);
  // Over: the check goes.
  expect(await checkQuiet(context, `${quietPrefix}j1`)).toBe('gone');
  expect((await context.schedules.list()).map(({ name }) => name)).toEqual([]);
});

test('the acknowledgement leaves a receipt under the wake that handed the job over, so its reply run counts as answered', async () => {
  const disk = memoryDisk();
  const clock = fixedClock(start);
  const wakeReceipts = receipts({
    disk,
    join,
    directory: 'run/chat/receipts',
    clock,
    wakeId: 'w1',
    id: () => crypto.randomUUID(),
  });
  const { work } = laterContext(
    {
      clock,
      disk,
      join,
      trace: (_name, run) =>
        run({ set: () => undefined, traceparent: () => undefined }),
      state: {
        run: (owner: string) => `run/${owner}`,
        jobs: 'state/jobs',
        jobFiles: '.jobs',
      },
      config: {
        jobPool: 3,
        budget: { perRunUsd: 5, perDayUsd: 50 },
        timeZone: 'UTC',
      },
      macro: async () => {
        throw new Error('no Macro in this test');
      },
      relay: async () => {
        throw new Error('no relay in this test');
      },
      log: { event: async () => undefined, file: (stream) => stream },
      side: { kind: 'script' },
    },
    {
      send: async (channelId) => ({ channelId, messageId: 'ack1' }),
      reply: async (channelId) => ({ channelId, messageId: 'ack2' }),
    },
    wakeReceipts,
    freeLock,
    'run/boot/record.json',
    {
      running: runningWakes({
        disk,
        join,
        directory: 'run/steer/running',
        requestKey,
      }),
      wakeId: () => undefined,
      stops: wakeStops(),
    }
  ).decorations;
  await work.start({ task: 'x', label: 'y', channelId: 'dm1', ack: 'On it.' });
  expect(await wakeReceipts.of('w1')).toEqual([
    { kind: 'post', channelId: 'dm1', messageId: 'ack1', at: start },
  ]);
});

test('what a wake is shown says where each job stands, in line', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.work.start({ task: 't', label: 'b' });
  await context.disk.write('.jobs/broken.md', '---\nid: [\n---\n');
  expect(await context.work.inFlight()).toBe(
    [
      '- j1 "a" (for channel dm1): queued, 1st in line; no update yet',
      '- j2 "b" (nobody waiting): queued, 2nd in line; no update yet',
      "- job file .jobs/broken.md can't be read, so it isn't run: the header isn't YAML: YAML Parse error: Unexpected token. Fix the file so it is a job again.",
    ].join('\n')
  );
});

test('what changed among the digests becomes commits to ask for', async () => {
  const context = area();
  const seen = new Map<string, string>();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  expect(changesSince(seen, (await context.jobs.list()).digests)).toEqual([
    { what: 'handed over', job: 'a', urgent: true },
  ]);
  expect(changesSince(seen, (await context.jobs.list()).digests)).toEqual([]);
  context.clock.advance(1_000);
  await reportProgress(context, { taskId: 'j1', kind: 'milestone', text: 'x' });
  expect(changesSince(seen, (await context.jobs.list()).digests)).toEqual([
    { what: 'milestone reported', job: 'a', urgent: true },
  ]);
});

test('a rescue forgets the messages it answers only once its job is saved', async () => {
  const conversation = {
    channelId: 'dm1',
    channel: 'Ada',
    messages: [
      {
        id: 'm1',
        root: 'm1',
        thread: null,
        dm: true,
        from: 'Ada',
        sender_id: 'u1',
        at: start,
        text: 'hello',
        channel_id: 'dm1',
        channel: 'Ada',
        mentioned: false,
        p: {},
      },
    ],
  };
  const answered: string[] = [];
  const history = {
    answered: async (_channel: string, ids: readonly string[]) =>
      void answered.push(...ids),
  };
  const context = area();
  const failing = later({
    ...context,
    id: () => 'j1',
    jobs: {
      ...context.jobs,
      change: async () => {
        throw new Error('disk full');
      },
    },
  });
  await expect(
    rescue(conversation, { work: failing, history })
  ).rejects.toThrow('disk full');
  expect(answered).toEqual([]);
  await rescue(conversation, { work: context.work, history });
  expect(answered).toEqual(['m1']);
  // Its name is said to whoever wrote (a quiet run's notice, the fallback
  // line), so it is theirs to read, not the runtime's. Being internal, it
  // creates no Macro task.
  const digest = await digestOf(context, 'j1');
  expect(digest.label).toBe('reply to your message');
  expect(digest.asker).toEqual({ channelId: 'dm1' });
  expect(digest.macroTaskId).toBeUndefined();
  expect(context.taskCalls).toEqual([]);
  expect(quietText(digest.label, 10)).toBe(
    "Still on \"reply to your message\", but I haven't made visible progress in 10 minutes. I'll tell you when I'm past it or if I'm stuck."
  );
});

test('a rescue creates no Macro task, keeps its reply target and quiet watchdog, and still answers', async () => {
  const conversation = {
    channelId: 'c1',
    channel: 'general',
    messages: [
      {
        id: 'm1',
        root: 'm1',
        thread: null,
        dm: false,
        from: 'Ada',
        sender_id: 'u1',
        at: start,
        text: 'hello',
        channel_id: 'c1',
        channel: 'general',
        mentioned: true,
        p: {},
      },
    ],
  };
  const history = { answered: async () => {} };
  const context = area({
    wake: async () => {
      // Quiet watchdog still posts to the conversation's thread with the label.
      context.clock.advance(10 * 60_000);
      expect(await checkQuiet(context, `${quietPrefix}j1`)).toBe('quiet');
      await finishTask(context, {
        taskId: 'j1',
        outcome: 'done',
        text: 'Here is the answer.',
      });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await rescue(conversation, { work: context.work, history });
  const digest = await digestOf(context, 'j1');
  expect(digest.asker).toEqual({ channelId: 'c1', root: 'm1' });
  expect(digest.macroTaskId).toBeUndefined();
  await syncTasks(context, (await context.jobs.list()).digests);
  await runAll(context);
  await syncTasks(context, (await context.jobs.list()).digests);
  expect(context.taskCalls).toEqual([]);
  expect(context.timerCalls).toEqual([]);
  expect(
    context.posted.map(({ channelId, root, text }) => ({
      channelId,
      root,
      text,
    }))
  ).toEqual([
    {
      channelId: 'c1',
      root: 'm1',
      text: "Still on \"reply to your message\", but I haven't made visible progress in 10 minutes. I'll tell you when I'm past it or if I'm stuck.",
    },
    {
      channelId: 'c1',
      root: 'm1',
      text: 'Here is the answer.',
    },
  ]);
});

test('a run whose start or end throws still frees the slot for the next job', async () => {
  const context = area();
  const schedules = {
    ...context.schedules,
    set: async () => ({ kind: 'invalid' as const, error: 'store is full' }),
  };
  const broken = { ...context, schedules };
  await context.work.start({
    task: 'first',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.work.start({ task: 'second', label: 'b' });
  await runAll(broken);
  expect((await digestOf(context, 'j1')).status).toBe('failed');
  expect((await digestOf(context, 'j2')).status).toBe('failed');
  expect(context.logged).toContainEqual({
    job: 'j1',
    error: 'Error: store is full',
  });
});

test('a run of this boot left running (its end went wrong) is settled before the next one starts', async () => {
  const context = area();
  await context.work.start({ task: 'stuck', label: 'a' });
  await context.work.start({ task: 'next', label: 'b' });
  await context.jobs.change('j1', (digest) =>
    digest === undefined
      ? undefined
      : claim(digest, 'boot-2', context.clock.now())
  );
  await runAll(context);
  expect((await digestOf(context, 'j1')).status).toBe('failed');
  expect(context.woken).toHaveLength(1);
  expect(context.woken[0]).toContain('next');
});

test('after a restart, a run that had given its final word is done, not run again', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.jobs.change('j1', (digest) =>
    digest === undefined
      ? undefined
      : claim(digest, 'boot-1', context.clock.now())
  );
  await finishTask(context, { taskId: 'j1', outcome: 'done', text: 'Done.' });
  await recover(context, { bootId: 'boot-2' });
  const digest = await digestOf(context, 'j1');
  expect(digest.status).toBe('done');
  await runAll(context);
  expect(context.woken).toEqual([]);
  // Only the ack and the final word: nothing said over it.
  expect(context.posted.map(({ text }) => text)).toEqual(['On it.', 'Done.']);
});

test('after a restart, a line that was being said for a run is not said again', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.jobs.change('j1', (digest) =>
    digest === undefined
      ? undefined
      : {
          ...claim(digest, 'boot-1', context.clock.now()),
          attempts: maxAttempts,
          run: {
            bootId: 'boot-1',
            startedAt: start,
            fallback: { status: 'pending' },
          },
        }
  );
  await recover(context, { bootId: 'boot-2' });
  expect((await digestOf(context, 'j1')).status).toBe('failed');
  expect(context.posted.map(({ text }) => text)).toEqual(['On it.']);
});

test("a job someone asked for is a Macro task of the teammate's own, which follows the job", async () => {
  const context = area({
    wake: async () => {
      await finishTask(context, {
        taskId: 'j1',
        outcome: 'done',
        text: 'Signed up.',
      });
      return { kind: 'done', reply: 'ok' };
    },
  });
  await doLater(context, {
    task: 'Sign up.',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  // Nobody asked: no task.
  await doLater(context, { task: 'tidy', label: 'tidy' });
  // Internal follow-up: reports back where asked, but no Macro task.
  await context.work.start({
    task: 'Answer unread notes.',
    label: 'answer messages for "sign up"',
    channelId: 'dm1',
    internal: true,
  });
  expect((await digestOf(context, 'j1')).macroTaskId).toBe('t1');
  expect((await digestOf(context, 'j2')).macroTaskId).toBeUndefined();
  expect((await digestOf(context, 'j3')).macroTaskId).toBeUndefined();
  expect((await digestOf(context, 'j3')).asker).toEqual({ channelId: 'dm1' });
  await syncTasks(context, (await context.jobs.list()).digests);
  await runAll(context);
  await syncTasks(context, (await context.jobs.list()).digests);
  // Brought level once per change: nothing more to do.
  await syncTasks(context, (await context.jobs.list()).digests);
  expect(context.taskCalls).toEqual([
    'create sign up',
    't1 in_progress',
    't1 priority medium',
    't1 completed',
    't1 comment Signed up.',
  ]);
});

test('a queued job takes the priority its owner gave its task in Macro, and gives its own to the task', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
    priority: 'high',
  });
  await syncTasks(context, (await context.jobs.list()).digests);
  expect(context.taskCalls).toContain('t1 priority high');
  // The owner makes it urgent in Macro: the next sync adopts it.
  context.taskPriorities.set('t1', 'urgent');
  await syncTasks(context, (await context.jobs.list()).digests);
  expect((await digestOf(context, 'j1')).priority).toBe('urgent');
  // And Medium in Macro is a normal job.
  context.taskPriorities.set('t1', 'medium');
  await syncTasks(context, (await context.jobs.list()).digests);
  expect((await digestOf(context, 'j1')).priority).toBe('normal');
  expect(context.taskCalls.filter((call) => call.includes('priority'))).toEqual(
    ['t1 priority high']
  );
});

test('a task write that fails is tried again next time; at boot, ended jobs are left alone', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  let failing = true;
  const flaky = {
    ...context,
    tasks: {
      ...context.tasks,
      setStatus: async (
        taskId: string,
        status:
          | 'in_progress'
          | 'completed'
          | 'canceled'
          | 'not_started'
          | 'in_review'
      ) => {
        if (failing) throw new Error('503');
        await context.tasks.setStatus(taskId, status);
      },
    },
  };
  await syncTasks(flaky, (await context.jobs.list()).digests);
  expect(context.logged).toContainEqual({
    task_sync: 'j1',
    error: 'Error: 503',
  });
  failing = false;
  await syncTasks(flaky, (await context.jobs.list()).digests);
  expect(context.taskCalls).toEqual([
    'create a',
    't1 in_progress',
    't1 priority medium',
  ]);
  const synced = new Map<string, Synced>();
  const done = { ...(await digestOf(context, 'j1')), status: 'done' as const };
  seedSynced(synced, [done]);
  expect(synced.get('j1')).toEqual({
    status: 'completed',
    priority: 'medium',
    commented: true,
  });
});

test('a job file whose digest names another job is unreadable, never run', async () => {
  const context = area();
  await context.work.start({ task: 't', label: 'a' });
  const text = context.disk.files.get('.jobs/j1.md') ?? '';
  await context.disk.write('.jobs/j9.md', text);
  const { digests, invalid } = await context.jobs.list();
  expect(digests.map(({ id }) => id)).toEqual(['j1']);
  expect(invalid).toEqual([
    { id: 'j9', error: 'its header names job j1, not j9' },
  ]);
  // Never overwritten: a change to it says why it can't.
  expect(context.jobs.change('j9', (digest) => digest)).rejects.toThrow(
    "its file can't be read"
  );
});

test('after a restart, a run that had given a final "failed" is failed, not run again', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.jobs.change('j1', (digest) =>
    digest === undefined
      ? undefined
      : claim(digest, 'boot-1', context.clock.now())
  );
  await finishTask(context, {
    taskId: 'j1',
    outcome: 'failed',
    text: 'Could not.',
  });
  await recover(context, { bootId: 'boot-2' });
  expect((await digestOf(context, 'j1')).status).toBe('failed');
  await runAll(context);
  expect(context.woken).toEqual([]);
});

test('an answer to an older blocker never resumes a job now waiting on a newer one', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.jobs.change('j1', (digest) =>
    digest === undefined
      ? undefined
      : claim(digest, 'boot-2', context.clock.now())
  );
  await reportProgress(context, {
    taskId: 'j1',
    kind: 'blocker',
    text: 'first?',
  });
  const blocker = (await digestOf(context, 'j1')).blocker;
  // A newer blocker, posted while the answer to the first was on its way.
  const jobs = context.jobs;
  const racing = {
    ...context,
    jobs: {
      ...jobs,
      change: async (...args: Parameters<typeof jobs.change>) => {
        context.clock.advance(60_000);
        await reportProgress(context, {
          taskId: 'j1',
          kind: 'blocker',
          text: 'second?',
        });
        return jobs.change(...args);
      },
    },
  };
  const answered = await resumeOn(racing, {
    channelId: 'dm1',
    entry: {
      id: 'm9',
      thread: blocker?.messageId ?? null,
      dm: true,
      from: 'Ada',
      sender_id: 'u1',
      at: '2026-01-05T10:00:30Z',
      text: 'yes',
    },
  });
  expect(answered).toBeUndefined();
  expect((await digestOf(context, 'j1')).answers).toEqual([]);
});

test('a boot whose start-up work failed tries again until it has all worked', async () => {
  const context = area();
  await context.work.start({ task: 't', label: 'a' });
  await context.jobs.change('j1', (digest) =>
    digest === undefined
      ? undefined
      : claim(digest, 'boot-1', context.clock.now())
  );
  let broken = true;
  const jobs = context.jobs;
  const flaky = {
    ...context,
    startup: { pending: { bootId: 'boot-2' } },
    jobs: {
      ...jobs,
      list: async () => {
        if (broken) throw new Error('disk gone');
        return jobs.list();
      },
    },
  };
  await startUp(flaky);
  expect(flaky.startup.pending).toEqual({ bootId: 'boot-2' });
  broken = false;
  await startUp(flaky);
  expect(flaky.startup.pending).toBeUndefined();
  expect((await digestOf(context, 'j1')).run?.outcome).toBe('lost');
});

test('three at once: urgent first, one computer job at a time, the rest alongside', async () => {
  const gates = new Map<string, () => void>();
  const started: string[] = [];
  const context = area({
    pool: 3,
    wake: async (text) => {
      const task = /task-(\w+)/.exec(text)?.[1] ?? '?';
      started.push(task);
      await new Promise<void>((resolve) => gates.set(task, resolve));
      return { kind: 'done', reply: 'ok' };
    },
  });
  const hand = async (
    task: string,
    extra: { priority?: 'urgent'; computer?: boolean } = {}
  ) => {
    await context.work.start({ task: `task-${task}`, label: task, ...extra });
    context.clock.advance(1_000);
  };
  await hand('a');
  await hand('b');
  await hand('c1', { computer: true });
  await hand('c2', { computer: true });
  await hand('d');
  await hand('u', { priority: 'urgent' });
  const until = async (count: number) => {
    for (let round = 0; round < 200 && started.length < count; round += 1)
      await new Promise((resolve) => setTimeout(resolve, 1));
  };
  const waiting = async (label: string) =>
    (await context.jobs.list()).digests.find((digest) => digest.label === label)
      ?.waiting;

  await runNext(context);
  await until(3);
  // The urgent job jumps the line; the pool is full.
  expect(started).toEqual(['u', 'a', 'b']);
  expect(await waiting('c1')).toBe('pool_full');

  gates.get('a')?.();
  await until(4);
  expect(started.at(-1)).toBe('c1');
  gates.get('b')?.();
  await until(5);
  // c2 waits for the computer; d runs alongside c1.
  expect(started.at(-1)).toBe('d');
  expect(await waiting('c2')).toBe('computer_busy');
  expect(await context.work.inFlight()).toContain('waiting for the computer');

  gates.get('c1')?.();
  await until(6);
  expect(started.at(-1)).toBe('c2');
  for (const task of ['u', 'd', 'c2']) gates.get(task)?.();
  while (context.pool.running.size > 0 || context.pool.picking)
    await new Promise((resolve) => setTimeout(resolve, 1));
  expect(
    (await context.jobs.list()).digests.every(
      ({ status }) => status === 'failed'
    )
  ).toBe(true);
});

test('the spending cap starts no new job, and says so on it', async () => {
  const context = area({ pool: 3, held: 'daily cap' });
  await context.work.start({ task: 't', label: 'a' });
  await runAll(context);
  expect(context.woken).toEqual([]);
  const [digest] = (await context.jobs.list()).digests;
  expect(digest?.waiting).toBe('held');
  expect(await context.work.inFlight()).toContain('held: no new task starts');
});

/** A wake `budgeted` ended out of AI credits. */
const outOfCredits: Woke = {
  kind: 'failed',
  reason: 'credits',
  error:
    'provider_error: 403 {"error":{"message":"out_of_ai_credits: Add credits."}}',
};

test('a run that ends out of AI credits pauses its job in place, says nothing, and frees the slot', async () => {
  const order: string[] = [];
  const context = area({
    wake: async (text) => {
      const which = text.includes('first') ? 'first' : 'second';
      order.push(which);
      return which === 'first' ? outOfCredits : { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 'first',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  context.clock.advance(1_000);
  await context.work.start({ task: 'second', label: 'b' });
  await runAll(context);
  const first = await digestOf(context, 'j1');
  expect(first.status).toBe('paused');
  expect(first.attempts).toBe(0);
  expect(first.run?.outcome).toBe('paused');
  expect(first.run?.fallback).toBeUndefined();
  expect(first.pausedAt).toBeDefined();
  expect(first.queuedAt).toBe(start);
  // Nothing said for it: the owner and whoever asked are told elsewhere.
  expect(context.posted.map(({ text }) => text)).toEqual(['On it.']);
  // The next job ran; the paused one isn't picked again.
  expect(order).toEqual(['first', 'second']);
  expect(context.pool.running.size).toBe(0);
});

test('credits back while a run is being refused: the job goes straight back in line, not paused', async () => {
  let runs = 0;
  const context = area({
    wake: async () => {
      runs += 1;
      if (runs > 1) return { kind: 'done', reply: 'ok' };
      // `usage.restored` is handled between the refusal and the hold.
      context.restores.count += 1;
      return outOfCredits;
    },
  });
  await context.work.start({ task: 't', label: 'tidy up', channelId: 'dm1' });
  await runAll(context);
  // Requeued, so the runner picked it again and it ran.
  expect(runs).toBe(2);
  expect((await digestOf(context, 'j1')).status).not.toBe('paused');
});

test('the daily cap’s refusal still ends the run as before', async () => {
  const context = area({
    wake: async () => ({
      kind: 'failed',
      error:
        "budget (already told): I've spent $50.00 today, which reaches my daily cap.",
    }),
  });
  await context.work.start({ task: 't', label: 'tidy up', channelId: 'dm1' });
  await runAll(context);
  expect((await digestOf(context, 'j1')).status).toBe('failed');
});

test("a run is timed on its job's Macro task, as a person's timer, from start to end however it ends", async () => {
  const context = area({
    wake: async (text) =>
      text.includes('credits') ? outOfCredits : { kind: 'done', reply: 'ok' },
  });
  await context.work.start({
    task: 'Sign up.',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  // Nobody asked: no task, so no timer.
  await context.work.start({ task: 'tidy', label: 'tidy' });
  await context.work.start({
    task: 'out of credits',
    label: 'pay',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runAll(context);
  expect(context.timerCalls).toEqual([
    'start t1',
    'stop t1',
    // Paused for credits: its time so far is logged too.
    'start t2',
    'stop t2',
  ]);
  expect(context.timing.size).toBe(0);
});

test('a timer a cut-off run left running is stopped when the agent boots', async () => {
  const context = area({});
  await context.tasks.startTimer('t9');
  const booting = { ...context, startup: { pending: { bootId: 'boot-2' } } };
  await startUp(booting);
  expect(context.timerCalls).toEqual(['start t9', 'stop t9']);
  expect(context.logged).toContainEqual({ timer_dangling: 'stopped' });
});

/** The cancel's ports over the area: its runner's pool, and a wait for the run's end that `sleep` bounds. */
const cancelPorts = (
  context: ReturnType<typeof area>,
  sleep: (milliseconds: number) => Promise<void>
): CancelPorts => ({
  jobs: context.jobs,
  running: context.pool.running,
  clock: { now: context.clock.now, sleep },
  trace: context.trace,
  wakes: context.steer.running,
  stops: context.stops,
  logCancelled: context.logCancelled,
});

/**
 * What a job's wake does as the Pi brain runs it: it is on record as the
 * job's, registers its stop, says it is running, and goes on until stopped.
 */
const runUntilStopped = async (
  context: ReturnType<typeof area>,
  wakeId: string,
  job: Job,
  running: () => void
): Promise<void> => {
  await context.steer.running.started({
    wakeId,
    event: 'digests',
    startedAt: start,
    job,
  });
  const stopped = Promise.withResolvers<void>();
  const unregister = context.stops.register(wakeId, stopped.resolve);
  running();
  await stopped.promise;
  unregister();
};

/** A wait that never ends: the run's end always comes first. */
const forever = (): Promise<void> => new Promise(() => {});

test('a running job called off stops its wake, ends cancelled with who stopped it, frees the computer, and says nothing', async () => {
  const started = Promise.withResolvers<void>();
  const context = area({
    wake: async (text) => {
      if (!text.includes('Book the flight.'))
        return { kind: 'done', reply: 'ok' };
      await runUntilStopped(
        context,
        'w1',
        { taskId: 'j1', label: 'book the flight' },
        started.resolve
      );
      return cancelledWake;
    },
    pool: 2,
  });
  await context.work.start({
    task: 'Book the flight.',
    label: 'book the flight',
    channelId: 'dm1',
    ack: 'On it.',
    computer: true,
  });
  await context.work.start({
    task: 'Fill the form.',
    label: 'fill the form',
    computer: true,
  });
  await runNext(context);
  await started.promise;
  expect((await digestOf(context, 'j2')).waiting).toBe('computer_busy');

  const answer = await cancelHere(cancelPorts(context, forever), {
    taskId: 'j1',
    reason: { by: 'call', note: 'Bo' },
  });
  await runAll(context);

  expect(answer).toEqual({ status: 'cancelled' });
  const job = await digestOf(context, 'j1');
  expect(job.status).toBe('cancelled');
  expect(job.cancel).toEqual({ by: 'call', note: 'Bo', at: start });
  expect(job.run?.outcome).toBe('cancelled');
  // Only the acknowledgement: no fallback line, no run for its leftovers.
  expect(context.posted.map(({ text }) => text)).toEqual(['On it.']);
  expect(context.cancelLines).toEqual([
    'Stopped "book the flight" before it finished, at Bo\'s request, on a call.',
  ]);
  expect(context.timerCalls).toEqual(['start t1', 'stop t1']);
  expect(
    await context.steer.running.expected(context.woken[0] ?? '')
  ).toBeUndefined();
  // The computer is free: the job behind it ran.
  expect(context.woken).toHaveLength(2);
  expect((await digestOf(context, 'j2')).attempts).toBe(1);
  await syncTasks(context, (await context.jobs.list()).digests);
  expect(context.taskCalls).toContain('t1 canceled');
  const cancelSpan = context.spans.recorded.find(
    ({ name }) => name === 'agent.job.cancel'
  );
  expect(cancelSpan?.attributes).toEqual({
    'agent.task_id': 'j1',
    'agent.job.cancel_by': 'call',
    'agent.job.cancel_self': false,
    'agent.job.cancel_reached': true,
    'agent.job.cancel_outcome': 'cancelled',
    'agent.job.cancel_wait_ms': 0,
  });
  const runSpan = context.spans.recorded.find(
    ({ name, attributes }) =>
      name === 'agent.task' && attributes['agent.task_id'] === 'j1'
  );
  expect(runSpan?.attributes['agent.job.status']).toBe('cancelled');
});

test("a wake that doesn't stop within the wait is answered stopping, and still ends the job cancelled", async () => {
  const started = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  const context = area({
    wake: async () => {
      started.resolve();
      await release.promise;
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 'Sort mail.',
    label: 'sort mail',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runNext(context);
  await started.promise;
  const waited: number[] = [];

  const answer = await cancelHere(
    cancelPorts(context, async (milliseconds) => {
      waited.push(milliseconds);
    }),
    { taskId: 'j1', reason: { by: 'owner', note: 'not needed' } }
  );

  expect(answer).toEqual({ status: 'stopping' });
  expect(waited).toEqual([10_000]);
  expect((await digestOf(context, 'j1')).status).toBe('running');
  release.resolve();
  await runAll(context);
  expect((await digestOf(context, 'j1')).status).toBe('cancelled');
  expect(context.posted.map(({ text }) => text)).toEqual(['On it.']);
  expect(context.cancelLines).toEqual([
    'Stopped "sort mail" before it finished, at my owner\'s request. Why: not needed',
  ]);
});

test('a run that gives its final word while the cancel is on its way keeps it', async () => {
  const started = Promise.withResolvers<void>();
  const context = area({
    wake: async () => {
      await finishTask(context, {
        taskId: 'j1',
        outcome: 'done',
        text: 'Booked.',
      });
      await runUntilStopped(
        context,
        'w1',
        { taskId: 'j1', label: 'book' },
        started.resolve
      );
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({
    task: 'Book.',
    label: 'book',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runNext(context);
  await started.promise;

  const answer = await cancelHere(cancelPorts(context, forever), {
    taskId: 'j1',
    reason: { by: 'agent' },
  });
  await runAll(context);

  expect(answer).toEqual({ status: 'alreadyFinished' });
  const job = await digestOf(context, 'j1');
  expect(job.status).toBe('done');
  expect(job.cancel).toBeUndefined();
  expect(context.cancelLines).toEqual([]);
});

test('a job that has ended is left as it is', async () => {
  const context = area();
  await context.work.start({ task: 'Tidy.', label: 'tidy' });
  await runAll(context);
  const before = await digestOf(context, 'j1');

  const answer = await cancelHere(cancelPorts(context, forever), {
    taskId: 'j1',
    reason: { by: 'owner' },
  });

  expect(answer).toEqual({ status: 'alreadyFinished' });
  expect(await digestOf(context, 'j1')).toEqual(before);
  expect(context.cancelLines).toEqual([]);
});

test('a job waiting its turn is cancelled at once and never runs', async () => {
  const context = area({ held: 'the daily cap' });
  await context.work.start({
    task: 'Tidy.',
    label: 'tidy',
    channelId: 'dm1',
    ack: 'Next.',
  });
  await runAll(context);
  expect((await digestOf(context, 'j1')).waiting).toBe('held');

  const answer = await cancelHere(cancelPorts(context, forever), {
    taskId: 'j1',
    reason: { by: 'agent', note: 'done by hand' },
  });
  await runAll(context);

  expect(answer).toEqual({ status: 'notRunning' });
  const job = await digestOf(context, 'j1');
  expect(job.status).toBe('cancelled');
  expect(job.waiting).toBeUndefined();
  expect(context.woken).toEqual([]);
  expect(context.cancelLines).toEqual([
    'Stopped "tidy" before it finished, on my own. Why: done by hand',
  ]);
  await expect(
    cancelHere(cancelPorts(context, forever), {
      taskId: 'j9',
      reason: { by: 'owner' },
    })
  ).rejects.toThrow('no task j9');
});

test("a job's own wake calling it off is answered stopping at once, never waiting on itself", async () => {
  const started = Promise.withResolvers<void>();
  const context = area({
    wake: async () => {
      await runUntilStopped(
        context,
        'w1',
        { taskId: 'j1', label: 'tidy' },
        started.resolve
      );
      return cancelledWake;
    },
  });
  await context.work.start({ task: 'Tidy.', label: 'tidy' });
  await runNext(context);
  await started.promise;

  const answer = await cancelHere(cancelPorts(context, forever), {
    taskId: 'j1',
    reason: { by: 'owner' },
    wakeId: 'w1',
  });
  await runAll(context);

  expect(answer).toEqual({ status: 'stopping' });
  expect((await digestOf(context, 'j1')).status).toBe('cancelled');
});

test("a script's cancel reaches the agent's process over the relay, with its wake and its trace", async () => {
  const context = area({ held: 'the daily cap' });
  await context.work.start({ task: 'Tidy.', label: 'tidy' });
  const parents: (string | undefined)[] = [];
  const asks: object[] = [];
  const handler = cancelHandler((ask, parent) => {
    asks.push(ask);
    parents.push(parent);
    return cancelHere(cancelPorts(context, forever), ask, parent);
  });
  const sent: string[] = [];
  const cancels = relayedCancel({
    relay: async () => ({ url: 'http://relay', token: 'capability' }),
    keyHeader: 'x-key',
    send: (request) => {
      sent.push(`${request.url} ${request.headers.get('x-key')}`);
      return handler(request);
    },
    trace: context.trace,
    wakeId: () => 'w7',
  });

  expect(
    await cancelJob(
      { cancels },
      { taskId: 'j1', reason: { by: 'call', note: ' Bo ' } }
    )
  ).toEqual({ status: 'notRunning' });
  expect(sent).toEqual(['http://relay/local/jobs/cancel capability']);
  expect(asks).toEqual([
    { taskId: 'j1', reason: { by: 'call', note: 'Bo' }, wakeId: 'w7' },
  ]);
  expect(parents).toEqual([context.spans.traceparent]);
  expect((await digestOf(context, 'j1')).cancel?.note).toBe('Bo');
  // What the agent's process refuses comes back as the error it is.
  await expect(
    cancels({ taskId: 'j9', reason: { by: 'owner' } })
  ).rejects.toThrow('no task j9');
  // A call's cancel names who asked; nothing is sent without it.
  await expect(
    cancelJob({ cancels }, { taskId: 'j1', reason: { by: 'call' } })
  ).rejects.toThrow('who on the call asked');
  await expect(
    cancelJob(
      { cancels },
      { taskId: 'j1', reason: { by: 'owner', note: 'x'.repeat(201) } }
    )
  ).rejects.toThrow('at most 200 characters');
  expect(sent).toHaveLength(2);
});

test('after a restart, a run called off before it is cancelled, never run again, and says nothing', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'a',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.jobs.change('j1', (digest) =>
    digest === undefined
      ? undefined
      : cancelAsked(
          claim(digest, 'boot-1', context.clock.now()),
          { by: 'owner' },
          context.clock.now()
        )
  );
  await recover(context, { bootId: 'boot-2' });
  await runAll(context);
  expect((await digestOf(context, 'j1')).status).toBe('cancelled');
  expect(context.woken).toEqual([]);
  expect(context.posted.map(({ text }) => text)).toEqual(['On it.']);
  expect(context.cancelLines).toEqual([
    'Stopped "a" before it finished, at my owner\'s request.',
  ]);
});
