import { expect, test } from 'bun:test';
import type { Woke } from '@macro-inc/muppet/core/agent';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import { invoke } from '../../../../test/invoke.ts';
import type { TraceSpan } from '../../../agent/claude.ts';
import {
  type HandedBy,
  type Principals,
  type Sealed,
  Sealed as SealedSchema,
} from '../../../agent/origin.ts';
import { sealKey, seals } from '../../../context/seals.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import {
  checkQuiet,
  rescue,
  runTask,
  settle,
} from '../../../events/handlers/later.ts';
import { receipts } from '../../chat/receipts.ts';
import { laterContext } from '../context.ts';
import {
  finishTask,
  later,
  laterModule,
  type Post,
  prefix,
  quietPrefix,
  reportProgress,
  request,
} from '../index.ts';
import { forTask, tasks as taskRecords } from '../tasks.ts';

const start = '2026-01-05T10:00:00Z';
const sealing = seals(sealKey());
const nobody = (): Sealed | undefined => undefined;
const asMember: Pick<Principals, 'of'> = {
  of: async (id) => ({ kind: 'member', userId: id }),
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

/** The later area over memory: a real scheduler and records, a chat that notes what was posted. */
const area = (
  options: {
    readonly failPosts?: boolean;
    readonly current?: () => Sealed | undefined;
  } = {}
) => {
  const current = options.current ?? nobody;
  const clock = fixedClock(start);
  const schedules = scheduler({ store: memoryStore(), clock, tz: 'UTC' });
  const disk = memoryDisk();
  let made = 0;
  const tasks = taskRecords({
    disk,
    join,
    directory: 'run/later/tasks',
    clock,
    id: () => `r${++made}`,
  });
  const posted: {
    channelId: string;
    root?: string;
    text: string;
    schedules: readonly string[];
  }[] = [];
  const post: Post = async ({ channelId, root }, text) => {
    if (options.failPosts === true) throw new Error('403');
    // What was on the clock when the line went out: the ack must follow the save.
    const names = (await schedules.list()).map(({ name }) => name);
    posted.push({
      channelId,
      ...(root === undefined ? {} : { root }),
      text,
      schedules: names,
    });
    return { messageId: `p${posted.length}` };
  };
  const traced = spans();
  let ids = 0;
  const work = later({
    schedules,
    clock,
    id: () => String(++ids),
    tasks,
    post,
    trace: traced.trace,
    current,
    seals: sealing,
  });
  const logged: object[] = [];
  return {
    current,
    seals: sealing,
    clock,
    schedules,
    tasks,
    post,
    posted,
    work,
    spans: traced,
    running: new Set<string>(),
    locks: new Map<string, Promise<unknown>>(),
    log: {
      event: async (_stream: string, entry: object) => {
        logged.push(entry);
      },
    },
    logged,
    trace: traced.trace,
  };
};

test('a task is saved, put on the clock, and only then acknowledged where it was asked', async () => {
  const context = area();
  const handed = await invoke(laterModule, 'doLater', context, {
    task: 'Find the invoice Ada asked for.',
    label: 'find invoice',
    channelId: 'c1',
    root: 'm1',
    ack: "On it, I'll report back here.",
  });
  expect(handed).toEqual({
    kind: 'succeeded',
    output: { id: `${prefix}1`, ack: 'posted' },
  });
  expect(context.posted).toEqual([
    {
      channelId: 'c1',
      root: 'm1',
      text: "On it, I'll report back here.",
      schedules: [`${prefix}1`],
    },
  ]);
  const [status] = await context.schedules.list();
  expect(status?.schedule).toEqual({
    at: start,
    why: 'find invoice',
    grace: '24h',
    data: {
      wake: request(
        {
          task: 'Find the invoice Ada asked for.',
          label: 'find invoice',
          channelId: 'c1',
          root: 'm1',
        },
        `${prefix}1`
      ),
      traceparent: context.spans.traceparent,
    },
  });
  expect((await context.tasks.read(`${prefix}1`))?.task.ack).toEqual({
    status: 'posted',
    messageId: 'p1',
  });
  expect(context.spans.recorded).toEqual([
    {
      name: 'agent.task.queue',
      attributes: {
        'agent.task_id': `${prefix}1`,
        'agent.task.reports_back': true,
        'chat.channel_id': 'c1',
        'agent.task.handed_by': 'unknown',
        'agent.task.sealed': false,
        'agent.task.ack': 'posted',
      },
    },
  ]);
});

test('a task that cannot be saved is never acknowledged', async () => {
  const context = area();
  const work = later({
    ...context,
    id: () => '1',
    schedules: {
      list: context.schedules.list,
      set: async () => ({ kind: 'invalid', error: 'store is full' }),
    },
  });
  await expect(
    work.start({ task: 'x', label: 'y', channelId: 'c1', ack: 'On it.' })
  ).rejects.toThrow('store is full');
  expect(context.posted).toEqual([]);
});

test('an acknowledgement that cannot be posted still leaves the task queued, and says so', async () => {
  const context = area({ failPosts: true });
  expect(
    await context.work.start({
      task: 'x',
      label: 'y',
      channelId: 'c1',
      ack: 'On it.',
    })
  ).toEqual({ id: `${prefix}1`, ack: 'failed' });
  expect((await context.schedules.list()).map(({ name }) => name)).toEqual([
    `${prefix}1`,
  ]);
});

test('a task for a conversation needs its acknowledgement; empty input hands nothing over', async () => {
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
  expect(
    (await invoke(laterModule, 'doLater', context, { task: 'x' })).kind
  ).toBe('invalid');
  expect(await context.schedules.list()).toEqual([]);
  expect(context.posted).toEqual([]);
});

test('a blocker is always posted, a milestone at most every ten minutes, and the final word exactly once', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'sign up',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  const progress = (kind: 'milestone' | 'blocker', text: string) =>
    reportProgress(context, { taskId: id, kind, text });

  expect(await progress('milestone', 'Form filled.')).toEqual({
    delivery: 'posted',
  });
  context.clock.advance(60_000);
  expect(await progress('milestone', 'Email typed.')).toEqual({
    delivery: 'coalesced',
  });
  expect(await progress('blocker', 'A check I cannot pass.')).toEqual({
    delivery: 'posted',
  });
  expect(await progress('blocker', 'A check I cannot pass.')).toEqual({
    delivery: 'coalesced',
  });
  context.clock.advance(10 * 60_000);
  expect(await progress('milestone', 'Past it.')).toEqual({
    delivery: 'posted',
  });
  expect(
    await finishTask(context, {
      taskId: id,
      outcome: 'done',
      text: 'Signed up.',
    })
  ).toEqual({ delivery: 'posted' });
  await expect(
    finishTask(context, { taskId: id, outcome: 'done', text: 'Again.' })
  ).rejects.toThrow('already finished');
  await expect(progress('milestone', 'After.')).rejects.toThrow(
    'already finished'
  );
  expect(context.posted.map(({ text }) => text)).toEqual([
    'On it.',
    'Form filled.',
    'A check I cannot pass.',
    'Past it.',
    'Signed up.',
  ]);
});

test('what a wake is shown says where each task stands, from its record', async () => {
  const context = area();
  expect(await context.work.inFlight()).toBe('None.');
  await context.schedules.set('tick', { every: '30m' });
  const { id } = await context.work.start({
    task: 'x',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  expect(await context.work.inFlight()).toBe(
    `- ${id} "sign up" (for channel dm1): waiting to start (queued 0 min ago); no update yet`
  );
  await context.tasks.saveRun(id, { status: 'running', startedAt: start });
  context.clock.advance(5 * 60_000);
  await reportProgress(context, {
    taskId: id,
    kind: 'blocker',
    text: 'The site wants a check I cannot pass.',
  });
  context.clock.advance(2 * 60_000);
  expect(await context.work.inFlight()).toBe(
    `- ${id} "sign up" (for channel dm1): running for 7 min; last update 2 min ago, blocker: "The site wants a check I cannot pass."`
  );
});

const wakeWith =
  (woke: Woke, during?: () => Promise<unknown>) => async (): Promise<Woke> => {
    await during?.();
    return woke;
  };

test("a run that ends without its final word has it said for it, and the task's schedules go", async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  let duringRun: readonly string[] = [];
  await runTask(
    {
      ...context,
      wake: wakeWith({ kind: 'done', reply: 'ok' }, async () => {
        duringRun = (await context.schedules.list()).map(({ name }) => name);
        return undefined;
      }),
    },
    { name: id, due: start },
    'do it',
    context.spans.traceparent
  );
  // While it ran, it was on record as running and watched for going quiet.
  expect(duringRun).toContain(`${quietPrefix}1`);
  expect(context.posted.at(-1)?.text).toBe(
    'About "sign up": I stopped before finishing, so it isn\'t done. Tell me if you\'d like me to try again.'
  );
  const record = await context.tasks.read(id);
  expect(record?.run).toMatchObject({
    status: 'finished',
    outcome: 'done',
    fallback: { status: 'posted' },
  });
  expect(await context.schedules.list()).toEqual([]);
  expect(context.running.size).toBe(0);
  // One span, in the trace of the hand-over that set the task.
  const taskSpan = context.spans.recorded.find(
    ({ name }) => name === 'agent.task'
  );
  expect(taskSpan?.parent).toBe(context.spans.traceparent);
  expect(taskSpan?.attributes).toMatchObject({
    'agent.task_id': id,
    'agent.schedule.outcome': 'done',
    'agent.task.final': 'fallback_posted',
  });
});

test('a run that gave its final word is not spoken for; a timed-out one is told as such', async () => {
  const reported = area();
  const first = await reported.work.start({
    task: 'x',
    label: 'one',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runTask(
    {
      ...reported,
      wake: wakeWith({ kind: 'done', reply: 'ok' }, () =>
        finishTask(reported, {
          taskId: first.id,
          outcome: 'failed',
          text: 'The site refused me.',
        })
      ),
    },
    { name: first.id, due: start },
    'do it',
    undefined
  );
  expect(reported.posted.map(({ text }) => text)).toEqual([
    'On it.',
    'The site refused me.',
  ]);
  expect((await reported.tasks.read(first.id))?.run?.outcome).toBe('failed');

  const late = area();
  const second = await late.work.start({
    task: 'x',
    label: 'two',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await runTask(
    {
      ...late,
      wake: wakeWith({ kind: 'failed', error: 'timed out after 60000ms' }),
    },
    { name: second.id, due: start },
    'do it',
    undefined
  );
  expect(late.posted.at(-1)?.text).toContain('I ran out of time');
  expect((await late.tasks.read(second.id))?.run?.outcome).toBe('timed_out');
});

test('a quiet run is reported once it has shown nothing for ten minutes, then checked again', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.tasks.saveRun(id, { status: 'running', startedAt: start });
  context.running.add(id);
  const check = `${quietPrefix}1`;

  context.clock.advance(4 * 60_000);
  await reportProgress(context, {
    taskId: id,
    kind: 'milestone',
    text: 'Form open.',
  });
  context.clock.advance(6 * 60_000);
  expect(await checkQuiet(context, check)).toBe('active');
  expect(context.posted).toHaveLength(2);

  context.clock.advance(4 * 60_000);
  expect(await checkQuiet(context, check)).toBe('quiet');
  expect(context.posted.at(-1)?.text).toBe(
    "Still on \"sign up\", but I haven't made visible progress in 10 minutes. I'll tell you when I'm past it or if I'm stuck."
  );
  const [next] = (await context.schedules.list()).filter(
    ({ name }) => name === check
  );
  expect(next?.schedule).toMatchObject({ at: '2026-01-05T10:44:00Z' });
});

test('a run on record as running that this process is not running was lost to a restart, and says so', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.tasks.saveRun(id, { status: 'running', startedAt: start });

  expect(await checkQuiet(context, `${quietPrefix}1`)).toBe('lost');
  expect(context.posted.at(-1)?.text).toContain(
    'I was restarted while working on it'
  );
  expect((await context.tasks.read(id))?.run?.outcome).toBe('lost');
  expect(await checkQuiet(context, `${quietPrefix}1`)).toBe('gone');
  expect(context.posted).toHaveLength(2);
});

test('a final word that cannot be posted is recorded as undelivered, never as delivered', async () => {
  const context = area({ failPosts: true });
  const { id } = await context.work.start({
    task: 'x',
    label: 'y',
    channelId: 'dm1',
    ack: 'On it.',
  });
  expect(await settle(context, id, 'failed')).toEqual({
    final: 'fallback_failed',
  });
  expect((await context.tasks.read(id))?.run?.fallback).toEqual({
    status: 'failed',
  });
});

test('the acknowledgement leaves a receipt under the wake that handed the task over, so its reply run counts as answered', async () => {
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
  const schedules = scheduler({ store: memoryStore(), clock, tz: 'UTC' });
  const { work } = laterContext(
    {
      clock,
      disk,
      join,
      trace: (_name, run) =>
        run({ set: () => undefined, traceparent: () => undefined }),
      state: { run: (owner: string) => `run/${owner}` },
      wakeOrigin: nobody,
      seals: sealing,
    },
    schedules,
    {
      send: async (channelId) => ({ channelId, messageId: 'ack1' }),
      reply: async (channelId) => ({ channelId, messageId: 'ack2' }),
    },
    wakeReceipts
  ).decorations;
  await work.start({ task: 'x', label: 'y', channelId: 'dm1', ack: 'On it.' });
  expect(await wakeReceipts.of('w1')).toEqual([
    { kind: 'post', channelId: 'dm1', messageId: 'ack1', at: start },
  ]);
});

test('a quiet check waiting on the end of a run never brings it back to life', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.tasks.saveRun(id, { status: 'running', startedAt: start });
  context.running.add(id);
  context.clock.advance(11 * 60_000);
  const ending = forTask(context.locks, id, () => settle(context, id, 'done'));
  const checked = checkQuiet(context, `${quietPrefix}1`);
  await ending;
  expect(await checked).toBe('gone');
  expect((await context.tasks.read(id))?.run?.status).toBe('finished');
  expect(context.posted.map(({ text }) => text)).not.toContain(
    expect.stringContaining('Still on')
  );
  expect(await context.schedules.list()).toEqual([]);
});

test('a final word that did not get through is tried again as it was written', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'y',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.tasks.addReport(id, {
    kind: 'final',
    text: 'Signed up as asked.',
    outcome: 'done',
    delivery: { status: 'failed' },
  });
  expect(await settle(context, id, 'done')).toEqual({
    final: 'fallback_posted',
  });
  expect(context.posted.at(-1)?.text).toBe('Signed up as asked.');
});

test('a task handed over whose acknowledgement cannot be recorded is still handed over, with its id', async () => {
  const context = area();
  let saves = 0;
  const work = later({
    ...context,
    id: () => '1',
    tasks: {
      ...context.tasks,
      saveTask: async (task) => {
        saves += 1;
        if (saves > 1) throw new Error('disk full');
        await context.tasks.saveTask(task);
      },
    },
  });
  expect(
    await work.start({ task: 'x', label: 'y', channelId: 'c1', ack: 'On it.' })
  ).toEqual({ id: `${prefix}1`, ack: 'posted' });
  expect(context.spans.recorded.at(-1)?.attributes).toMatchObject({
    'agent.task.ack_unrecorded': true,
  });
});

test('a final word posted but never recorded as delivered is not spoken over', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'y',
    channelId: 'dm1',
    ack: 'On it.',
  });
  // What a crash between posting the final word and recording it leaves.
  await context.tasks.addReport(id, {
    kind: 'final',
    text: 'Signed up as asked.',
    outcome: 'done',
    delivery: { status: 'pending' },
  });
  expect(await settle(context, id, 'done')).toEqual({ final: 'unconfirmed' });
  expect(context.posted).toHaveLength(1);
});

test('a final word is on record before it is posted, then recorded as delivered in the same report', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'y',
    channelId: 'dm1',
    ack: 'On it.',
  });
  const seen: string[] = [];
  const watched = {
    ...context,
    post: async (where: Parameters<Post>[0], text: string) => {
      const record = await context.tasks.read(id);
      seen.push(
        ...(record?.reports.map(({ delivery }) => delivery.status) ?? [])
      );
      return context.post(where, text);
    },
  };
  expect(
    await finishTask(watched, { taskId: id, outcome: 'done', text: 'Done.' })
  ).toEqual({ delivery: 'posted' });
  expect(seen).toEqual(['pending']);
  expect((await context.tasks.read(id))?.reports).toMatchObject([
    { kind: 'final', delivery: { status: 'posted' } },
  ]);
});

test('a run that has been settled takes no more reports, so nobody hears two final words', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'y',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await settle(context, id, 'timed_out');
  await expect(
    finishTask(context, {
      taskId: id,
      outcome: 'done',
      text: 'Done after all.',
    })
  ).rejects.toThrow('already finished');
  await expect(
    reportProgress(context, { taskId: id, kind: 'blocker', text: 'Stuck.' })
  ).rejects.toThrow('already finished');
  expect(context.posted).toHaveLength(2);
});

test('two final words at once from one process: only one is posted', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'y',
    channelId: 'dm1',
    ack: 'On it.',
  });
  const results = await Promise.allSettled([
    finishTask(context, { taskId: id, outcome: 'done', text: 'Done.' }),
    finishTask(context, { taskId: id, outcome: 'done', text: 'Done!' }),
  ]);
  expect(results.map(({ status }) => status)).toEqual([
    'fulfilled',
    'rejected',
  ]);
  expect(context.posted).toHaveLength(2);
});

test('a blocker repeated but kept back is not a sign of life', async () => {
  const context = area();
  const { id } = await context.work.start({
    task: 'x',
    label: 'sign up',
    channelId: 'dm1',
    ack: 'On it.',
  });
  await context.tasks.saveRun(id, { status: 'running', startedAt: start });
  context.running.add(id);
  await reportProgress(context, {
    taskId: id,
    kind: 'blocker',
    text: 'The CAPTCHA will not pass.',
  });
  for (const _ of [1, 2]) {
    context.clock.advance(9 * 60_000);
    expect(
      await reportProgress(context, {
        taskId: id,
        kind: 'blocker',
        text: 'The CAPTCHA will not pass.',
      })
    ).toEqual({ delivery: 'coalesced' });
  }
  expect(await checkQuiet(context, `${quietPrefix}1`)).toBe('quiet');
});

test('a rescue forgets the messages it answers only once its task is saved', async () => {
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
  const failing = later({
    ...area(),
    id: () => '1',
    schedules: {
      list: async () => [],
      set: async () => ({ kind: 'invalid', error: 'store is full' }),
    },
  });
  await expect(
    rescue(conversation, { work: failing, history, principals: asMember })
  ).rejects.toThrow('store is full');
  expect(answered).toEqual([]);
  await rescue(conversation, {
    work: area().work,
    history,
    principals: asMember,
  });
  expect(answered).toEqual(['m1']);
});

const fromAna: HandedBy = {
  principal: { kind: 'member', userId: 'macro|ana@example.com' },
  source: {
    kind: 'chat',
    channelId: 'c1',
    channel: 'launch',
    messageIds: ['m1'],
    dm: false,
    mentioned: true,
  },
};
const anasWake: Sealed = sealing.seal(fromAna);

test("a task keeps its wake's sealed origin, so the run it starts knows who asked", async () => {
  const context = area({ current: () => anasWake });
  await context.work.start({ task: 'x', label: 'y' });
  const [status] = await context.schedules.list();
  expect(status?.schedule.data).toMatchObject(anasWake);
  expect(context.spans.recorded.at(-1)?.attributes).toMatchObject({
    'agent.task.handed_by': 'member',
    'agent.task.sealed': true,
  });
});

test("who asked comes from the runtime: what the caller gives wins over the wake's, and doLater can't give one", async () => {
  const context = area({ current: () => anasWake });
  const owner: HandedBy = {
    principal: { kind: 'owner', userId: 'macro|owner@example.com' },
    source: { kind: 'call', callId: 'call-1' },
  };
  await context.work.start({ task: 'x', label: 'y' }, owner);
  // A model passing an origin in doLater's input: refused by its types.
  expect(
    (
      await invoke(laterModule, 'doLater', context, {
        task: 'x',
        label: 'y',
        origin: owner,
      })
    ).kind
  ).toBe('invalid');
  await invoke(laterModule, 'doLater', context, { task: 'z', label: 'w' });
  const [first, second] = (await context.schedules.list()).map(({ schedule }) =>
    JSON.stringify(schedule.data)
  );
  expect(first).toContain('"principal":{"kind":"owner"');
  expect(second).toContain('"principal":{"kind":"member"');
});

test('outside a wake a task records no origin, and wakes as legacy', async () => {
  const context = area();
  await context.work.start({ task: 'x', label: 'y' });
  const [status] = await context.schedules.list();
  expect(status?.schedule.data).not.toHaveProperty('origin');
});

test('a rescue keeps who wrote the messages it answers', async () => {
  const context = area();
  await rescue(
    {
      channelId: 'c1',
      channel: 'launch',
      messages: [
        {
          id: 'm1',
          root: 'm1',
          thread: null,
          dm: false,
          from: 'Ana',
          sender_id: 'macro|ana@example.com',
          at: start,
          text: 'hello',
          channel_id: 'c1',
          channel: 'launch',
          mentioned: true,
          p: {},
        },
      ],
    },
    {
      work: context.work,
      history: { answered: async () => undefined },
      principals: asMember,
    }
  );
  const [status] = await context.schedules.list();
  expect(status?.schedule.data).toMatchObject({
    origin: { principal: { kind: 'member', userId: 'macro|ana@example.com' } },
  });
  expect(sealing.verify(SealedSchema.parse(status?.schedule.data))).toBe(true);
});
