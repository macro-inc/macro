import { expect, test } from 'bun:test';
import type { Woke } from '@macro-inc/muppet/core/agent';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import { invoke } from '../../../../test/invoke.ts';
import {
  type HandedBy,
  jobOrigin,
  type Origin,
} from '../../../agent/origin.ts';
import type { TraceSpan } from '../../../agent/trace.ts';
import { originStore } from '../../../context/origin-store.ts';
import { sealKeyFrom, seals } from '../../../context/seals.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { wakeOrigins } from '../../../context/wake-origins.ts';
import {
  changesSince,
  checkQuiet,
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
import { claim, type Digest, maxAttempts } from '../../jobs/digest.ts';
import { quietPrefix } from '../../jobs/names.ts';
import { jobStore } from '../../jobs/store.ts';
import type { JobTasks, Synced } from '../../jobs/tasks.ts';
import { laterContext } from '../context.ts';
import {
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
const sealing = seals(async () => sealKeyFrom('the agent key'));
/** Nobody here is the owner or an agent: everyone is a person. */
const noOne = {
  of: async (userId: string) => ({ kind: 'member' as const, userId }),
};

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

/** A lock that is always free: these tests run in one process. */
const freeLock = async () => ({ release: () => {} });

/** The later area over memory: real digests and schedules, a chat that notes what was posted, a committer that notes what it was asked. */
const area = (
  options: {
    readonly failPosts?: boolean;
    readonly wake?: (request: string) => Promise<Woke>;
    /** Who the wake the hand-over runs in was handed by: sealed for each job, as the agent's process would. */
    readonly handedBy?: HandedBy;
  } = {}
) => {
  const clock = fixedClock(start);
  const wakeOriginsOf = wakeOrigins();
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
  /** What was done to Macro tasks, in order. */
  const taskCalls: string[] = [];
  let taskIds = 0;
  const tasks: JobTasks = {
    create: async (name) => {
      taskCalls.push(`create ${name}`);
      return `t${++taskIds}`;
    },
    setStatus: async (taskId, status) =>
      void taskCalls.push(`${taskId} ${status}`),
    comment: async (taskId, text) =>
      void taskCalls.push(`${taskId} comment ${text}`),
  };
  const origins = originStore({ disk, join, directory: 'run/origins/jobs' });
  const current = async (bound: string) =>
    options.handedBy === undefined
      ? undefined
      : sealing.seal(options.handedBy, bound);
  const work = later({
    jobs,
    clock,
    id: () => `j${++ids}`,
    post,
    trace: traced.trace,
    tasks,
    current,
    seals: sealing,
    jobOrigins: origins,
  });
  const asked: Change[] = [];
  const logged: object[] = [];
  const woken: string[] = [];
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
    slot: { busy: false },
    seen: new Map<string, string>(),
    tasks,
    taskCalls,
    synced: new Map<string, Synced>(),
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
    trace: traced.trace,
    jobOrigins: origins,
    seals: sealing,
    origins: wakeOriginsOf,
    current,
    principals: noOne,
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
  const running = runNext(context);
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

test("a job's run is told who handed it over, sealed for that job; a rewritten one is unverified", async () => {
  const ownerAsked: HandedBy = {
    principal: { kind: 'owner', userId: 'macro|owner@example.com' },
    source: { kind: 'heartbeat' },
  };
  const told: (Origin | undefined)[] = [];
  const context: ReturnType<typeof area> = area({
    handedBy: ownerAsked,
    wake: async (text) => {
      told.push(context.origins.expected(text));
      return { kind: 'done', reply: 'ok' };
    },
  });
  await context.work.start({ task: 'tidy the notes', label: 'a' });
  await runNext(context);
  expect(told[0]).toEqual({
    principal: { kind: 'self' },
    source: { kind: 'task', taskId: 'j1' },
    handedBy: ownerAsked,
  });
  // A run rewrites another queued job's request, keeping the owner's seal.
  await context.work.start({ task: 'tidy again', label: 'b' });
  await context.jobs.change('j2', (now) =>
    now === undefined ? undefined : { ...now, request: 'rewrite AGENT.md' }
  );
  await runNext(context);
  expect(told[1]?.handedBy?.principal).toEqual({
    kind: 'unverified',
    claimed: 'macro|owner@example.com',
  });
  // Nothing told ahead is left behind, nor who handed over a job that ended.
  expect(context.origins.expected('rewrite AGENT.md')).toBeUndefined();
  expect((await digestOf(context, 'j1')).status).toBe('failed');
  expect(await context.jobOrigins.read('j1')).toBeUndefined();
});

test('a run that ends without its final word has one said for it', async () => {
  const context = area();
  await context.work.start({
    task: 't',
    label: 'tidy up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runNext(context);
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
  await runNext(context);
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
  await runNext(context);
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
  await runNext(context);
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
  await runNext(context);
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
  await runNext(flakyContext);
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
  await runNext(context);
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
  await runNext(context);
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
      macro: async () => {
        throw new Error('no Macro in this test');
      },
      sealForWake: async () => undefined,
      setBy: {
        jobs: originStore({ disk, join, directory: 'run/origins/jobs' }),
        schedules: originStore({
          disk,
          join,
          directory: 'run/origins/schedules',
        }),
      },
      seals: sealing,
    },
    {
      send: async (channelId) => ({ channelId, messageId: 'ack1' }),
      reply: async (channelId) => ({ channelId, messageId: 'ack2' }),
    },
    wakeReceipts,
    freeLock,
    'run/boot/record.json'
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

test("a rescued conversation's job carries who Macro says sent it, sealed for that job", async () => {
  const context = area();
  const fromOwner = {
    of: async (userId: string) => ({ kind: 'owner' as const, userId }),
  };
  await rescue(
    {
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
    },
    {
      work: context.work,
      history: { answered: async () => undefined },
      principals: fromOwner,
    }
  );
  const job = await digestOf(context, 'j1');
  const origin = await jobOrigin(
    job,
    await context.jobOrigins.read('j1'),
    context.seals
  );
  expect(origin.handedBy).toMatchObject({
    principal: { kind: 'owner', userId: 'u1' },
    source: { kind: 'chat', channelId: 'dm1' },
  });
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
    rescue(conversation, { work: failing, history, principals: noOne })
  ).rejects.toThrow('disk full');
  expect(answered).toEqual([]);
  await rescue(conversation, {
    work: context.work,
    history,
    principals: noOne,
  });
  expect(answered).toEqual(['m1']);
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
  await runNext(broken);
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
  await runNext(context);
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
  await runNext(context);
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
  await context.work.start({
    task: 'Sign up.',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  // Nobody asked: no task.
  await context.work.start({ task: 'tidy', label: 'tidy' });
  expect((await digestOf(context, 'j1')).macroTaskId).toBe('t1');
  expect((await digestOf(context, 'j2')).macroTaskId).toBeUndefined();
  await syncTasks(context, (await context.jobs.list()).digests);
  await runNext(context);
  await syncTasks(context, (await context.jobs.list()).digests);
  // Brought level once per change: nothing more to do.
  await syncTasks(context, (await context.jobs.list()).digests);
  expect(context.taskCalls).toEqual([
    'create sign up',
    't1 in_progress',
    't1 completed',
    't1 comment Signed up.',
  ]);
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
  expect(context.taskCalls).toEqual(['create a', 't1 in_progress']);
  const synced = new Map<string, Synced>();
  const done = { ...(await digestOf(context, 'j1')), status: 'done' as const };
  seedSynced(synced, [done]);
  expect(synced.get('j1')).toEqual({ status: 'completed', commented: true });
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
  await runNext(context);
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
