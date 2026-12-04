import { expect, test } from 'bun:test';
import type { Agent, Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { channel } from '@macro-inc/muppet/core/event';
import { parallel } from '@macro-inc/muppet/runtimes/parallel';
import {
  type Fired,
  memoryStore,
  scheduler,
} from '@macro-inc/muppet/utilities/schedules';
import { spanRing } from '@macro-inc/muppet/utilities/telemetry';
import {
  budgeted,
  fileCreditsTold,
  fileLedger,
  recordSpend,
} from '../../../agent/budget.ts';
import { roles } from '../../../agent/roles.ts';
import { passthrough, type Trace } from '../../../agent/trace.ts';
import { config as makeConfig } from '../../../context/config.ts';
import { memoryCredentials } from '../../../context/credentials.ts';
import { unrecorded } from '../../../context/effects.ts';
import type { Base } from '../../../context/index.ts';
import { log as makeLog } from '../../../context/log.ts';
import type { Ran, Shell } from '../../../context/shell.ts';
import { state as makeState } from '../../../context/state.ts';
import { watchedRing } from '../../../context/telemetry.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { MacroUserId } from '../../../context/user-id.ts';
import { heartbeatHandlers } from '../../../events/handlers/heartbeat.ts';
import type { Receipt } from '../../chat/receipts.ts';
import { logs, paths } from '../config.ts';
import { gitOf, type HeartbeatContext } from '../context.ts';
import { heartbeatCapabilities } from '../index.ts';
import { lateRequest } from '../prompt.ts';
import { restartCheck, tick } from '../schedules.ts';
import type { StuckCheck } from '../stuck.ts';

const root = '/agent';
const owner = 'macro|owner@example.com';
const ownerDm = 'dm-owner';
const ok = (stdout = ''): Ran => ({ code: 0, stdout, stderr: '' });
const no: Ran = { code: 1, stdout: '', stderr: '' };

/** The agent with a stand-in for itself, for Macro, for git, and firings pushed by hand. */
const setup = (
  trace: Trace = passthrough,
  over: Partial<HeartbeatContext['heartbeat']> = {}
) => {
  const disk = memoryDisk();
  const clock = fixedClock('2026-11-09T15:00:00Z');
  const config = makeConfig({
    root,
    behavior: '/teammate/behavior',
    home: '/home/owner',
    join,
    settings: {
      owner: MacroUserId.parse(owner),
      me: MacroUserId.parse('macro|agent@example.com'),
      name: 'Agent',
      email: 'agent@example.com',
      timeZone: 'America/New_York',
    },
    roles: roles(undefined, 'config/models.json'),
  });
  const state = makeState({ root, join });
  const ran: string[] = [];
  /** Who each commit was made as. */
  const authors: string[] = [];
  /** What another area hands the heartbeat to watch; empty is nothing. */
  const watched = { section: '' };
  // A repository with no remote and something to commit.
  const shell: Shell = {
    run: async (argv, options) => {
      const line = argv.join(' ');
      ran.push(line);
      if (line.includes('commit -q -m'))
        authors.push(
          `${options?.env?.GIT_AUTHOR_NAME} <${options?.env?.GIT_AUTHOR_EMAIL}>`
        );
      if (line.includes('remote get-url')) return no;
      if (line.includes('diff --cached --quiet')) return no;
      // The library wrote a job: its commit takes it.
      if (line.includes('diff --cached --name-only'))
        return ok('state/jobs/j1.json\0');
      return ok();
    },
    start: () => {
      throw new Error('nothing is started');
    },
    alive: () => false,
  };
  const base: Base = {
    config,
    authority: { owner: () => config.owner, refresh: async () => {} },
    state,
    disk,
    files: disk,
    clock,
    ring: watchedRing(spanRing({ clock }), () => undefined),
    shell,
    credentials: memoryCredentials(),
    log: makeLog({ directory: state.log('agent'), join, disk, clock }),
    join,
    macro: async () => {
      throw new Error('Macro is not reached');
    },
    environment: async () => ({}),
    relay: async () => {
      throw new Error('no relay');
    },
    relayed: async () => ({}),
    trace,
    effects: unrecorded,
    sandbox: [],
    browserEndpoint: 'http://127.0.0.1:9223',
    side: { kind: 'script' },
  };
  const lock = { held: false };
  const heartbeat: HeartbeatContext['heartbeat'] = {
    git: gitOf(base),
    paths: paths({ state, join }),
    stateRoot: join(root, 'state'),
    buckets: {
      memory: join(root, 'state', 'memory'),
      private: join(root, 'state', 'private'),
      run: join(root, 'state', 'run'),
      log: join(root, 'state', 'log'),
      jobs: join(root, 'state', 'jobs'),
    },
    lock: async () => {
      if (lock.held) return undefined;
      lock.held = true;
      return {
        release: () => {
          lock.held = false;
        },
      };
    },
    tree: { entries: async () => [] },
    digest: (text) => new Bun.CryptoHasher('sha256').update(text).digest('hex'),
    scratch: { make: async () => '/scratch', remove: async () => undefined },
    sections: [async () => watched.section],
    prune: [],
    restart: undefined,
    busy: [],
    startedAt: Temporal.Instant.from('2026-11-09T15:00:00Z'),
    restartSaid: new Map(),
    awake: new Map(),
    ...over,
  };

  const wakes: {
    request: string;
    end: (woke: Woke) => void;
    /** The wake's script posts in the owner's DM, leaving its receipt. */
    dmOwner: () => void;
  }[] = [];
  /** Each wake's id, by the event's payload, and what each wake sent. */
  const wakeIds = new WeakMap<object, string>();
  const receipts = new Map<string, Receipt[]>();
  const agent: Agent = {
    wake: ({ request, event }) =>
      new Promise<Woke>((end) => {
        const id = `wake-${wakes.length + 1}`;
        if (typeof event.payload === 'object' && event.payload !== null)
          wakeIds.set(event.payload, id);
        wakes.push({
          request,
          end,
          dmOwner: () =>
            receipts.set(id, [
              ...(receipts.get(id) ?? []),
              {
                kind: 'post',
                channelId: ownerDm,
                messageId: 'hello',
                at: '2026-11-09T15:00:01Z',
              },
            ]),
        });
      }),
  };
  const sent: string[] = [];
  /** Macro's chat, which a test can take down. */
  const macro = { down: false };
  const schedules = scheduler({
    store: memoryStore(),
    clock,
    tz: config.timeZone,
  });
  const firings = channel<Fired>();
  const checks = channel<StuckCheck>('dependent');
  const agentBehavior = behavior()
    .decorate(base)
    .decorate({ agent, schedules, heartbeat })
    .decorate({
      stuckChecks: { push: checks.push },
      budgetToday: async () => ({
        spent: 0,
        perDayUsd: 10,
        began: clock.now().subtract({ hours: 1 }),
      }),
      jobs: { list: async () => ({ digests: [], invalid: [] }) },
      commits: { failingSince: () => undefined },
    })
    .decorate({
      chat: {
        dm: async (userId: string, text: string) => {
          if (macro.down) throw new Error('Macro is unreachable');
          sent.push(`${userId}: ${text}`);
          return { channelId: ownerDm, messageId: 'm' };
        },
        dmChannel: async (userId: string) => {
          if (macro.down) throw new Error('Macro is unreachable');
          if (userId !== owner) throw new Error(`no DM with ${userId}`);
          return ownerDm;
        },
      },
      receipts: {
        of: async (id: string) => receipts.get(id) ?? [],
        clear: async (id: string) => {
          receipts.delete(id);
        },
      },
      wakes: {
        of: (payload: unknown) =>
          typeof payload === 'object' && payload !== null
            ? wakeIds.get(payload)
            : undefined,
      },
    })
    .use(heartbeatCapabilities)
    .use(
      heartbeatHandlers(
        { sources: { schedules: firings.source } },
        { sources: { stuckChecks: checks.source } }
      )
    )
    .on(
      (sources) => sources.hooks.failed,
      async ({ kind, error }) => {
        sent.push(`failed ${kind}: ${error}`);
      }
    );
  const running = agentBehavior.run(
    parallel({
      systemPrompt: '',
      load: async () => {
        throw new Error('no script is run');
      },
      signatures: async () => '',
      script: { file: join(root, 'script.ts'), name: 'Script' },
    })
  );
  /** Lets everything already resolved run, without any time passing. */
  const settle = async (): Promise<void> => {
    for (let turn = 0; turn < 50; turn += 1)
      await new Promise<void>((resolve) => setImmediate(resolve));
  };
  const fire = async (
    name: string,
    data?: Fired['data'],
    when: Pick<Fired, 'due' | 'late'> = { due: '2026-11-09T15:00:00Z' }
  ): Promise<void> => {
    await settle();
    await firings.push({
      name,
      ...when,
      ...(data === undefined ? {} : { data }),
    });
  };
  const logged = async (stream: string): Promise<readonly unknown[]> =>
    ((await disk.read(base.log.file(stream))) ?? '')
      .split('\n')
      .filter((line) => line !== '')
      .map((line): unknown => JSON.parse(line));
  const commits = () =>
    ran.flatMap((line) => line.match(/commit -q -m (.*?) -- /)?.[1] ?? []);
  return {
    disk,
    watched,
    ran,
    authors,
    heartbeat,
    schedules,
    wakes,
    sent,
    macro,
    fire,
    settle,
    logged,
    commits,
    stop: async () => {
      firings.close();
      checks.close();
      await running;
    },
  };
};

test("a tick commits the library's records, wakes the agent without waiting for it, holds the next tick while it runs, and commits nothing of the wake's", async () => {
  const box = setup();
  box.watched.section = '## Leftovers\n- a';
  await box.fire(tick);
  expect(box.wakes).toHaveLength(1);
  expect(box.wakes[0]?.request).toContain(
    '## Why you woke: snapshot changed\n## Snapshot now\n## Leftovers\n- a'
  );
  expect(box.commits()).toEqual(['teammate: sync']);

  // The next half hour comes while it is still working.
  await box.fire(tick);
  expect(box.wakes).toHaveLength(1);
  expect(await box.logged(logs.heartbeat)).toContainEqual(
    expect.objectContaining({ woke: false, held: true })
  );

  box.wakes[0]?.end({ kind: 'done', reply: 'done' });
  await box.settle();
  // The wake's own changes are the agent's to commit, not the heartbeat's.
  expect(box.commits()).toEqual(['teammate: sync']);
  expect(box.heartbeat.awake.size).toBe(0);
  expect(await box.disk.read(box.heartbeat.paths.cursor)).toContain(
    '"lastRun": "2026-11-09T15:00:00Z"'
  );

  // Nothing changed since: the next tick leaves it asleep.
  await box.fire(tick);
  await box.settle();
  expect(box.wakes).toHaveLength(1);
  expect((await box.logged(logs.schedules)).length).toBe(3);
  await box.stop();
});

test('with nothing watched and a healthy repository, a tick commits and wakes nobody', async () => {
  const box = setup();
  await box.fire(tick);
  await box.fire(tick);
  await box.settle();
  expect(box.wakes).toHaveLength(0);
  expect(box.commits()).toEqual(['teammate: sync', 'teammate: sync']);
  await box.stop();
});

test("with no remote nothing is pulled or pushed, nothing is asked of GitHub, and the library's commit is the agent's", async () => {
  const box = setup();
  await box.fire(tick);
  await box.settle();
  expect(box.ran.some((line) => / (push|pull) /.test(line))).toBe(false);
  expect(box.ran.some((line) => line.startsWith('gh '))).toBe(false);
  expect(box.authors).toEqual(['Agent <agent@example.com>']);
  await box.stop();
});

test('a wake refused for the budget tells the owner once, and commits nothing', async () => {
  const box = setup();
  const disk = memoryDisk();
  const clock = fixedClock('2026-11-09T15:00:00Z');
  const ledger = fileLedger({ disk, join, directory: '/budget' });
  await recordSpend({ ledger, clock, timeZone: 'UTC' })({
    event: 'x',
    cost_usd: 1,
  });
  const over = budgeted({
    agent: { wake: async () => ({ kind: 'done', reply: '' }) },
    ledger,
    caps: { perDayUsd: 1 },
    clock,
    timeZone: 'UTC',
    credits: fileCreditsTold({ disk, join, directory: '/budget' }),
    owner: {
      tell: async () => ({ outcome: 'sent' }),
      log: async () => undefined,
      trace: passthrough,
    },
  });
  const refusals = await Promise.all(
    [0, 1].map(async () => {
      const woke = await over.wake({
        request: '',
        systemPrompt: '',
        event: { name: 'schedules', payload: {} },
        state: {
          code: {
            catalog: '',
            script: { file: '', name: '' },
            execute: async () => ({ kind: 'failed', error: '', logs: '' }),
            describe: async () => '',
          },
        },
      });
      return woke.kind === 'failed' ? woke.error : '';
    })
  );

  box.watched.section = '## Leftovers\n- a';
  await box.fire(tick);
  const before = box.commits().length;
  box.wakes[0]?.end({ kind: 'failed', error: refusals[0] ?? '' });
  await box.settle();
  await box.fire('standing', { wake: 'again' });
  await box.settle();
  box.wakes[1]?.end({ kind: 'failed', error: refusals[1] ?? '' });
  await box.settle();
  const told = box.sent.filter((line) => line.startsWith(`${owner}: `));
  expect(told).toHaveLength(1);
  expect(told[0]).toContain('daily cap');
  expect(box.commits()).toHaveLength(before);
  await box.stop();
});

test('schedules that say what they do: a line to the owner, a wake, a watch; other names are left to their owners', async () => {
  const box = setup();
  await box.schedules.set('nudge', { at: '2026-11-09T15:00:00Z' });
  await box.schedules.set('watch', { every: '10m' });
  await box.schedules.set('standing', { every: '10m' });

  await box.fire('mail-review');
  await box.fire('standing', { dmOwner: 'every time' });
  await box.fire('nudge', { dmOwner: 'the thing' });
  await box.fire('watch', { dmOwner: 'delivered', ifFile: '/tmp/DELIVERED' });
  await box.settle();
  expect(box.sent).toEqual([`${owner}: every time`, `${owner}: the thing`]);
  // A one-shot that fired leaves; a recurring one and a watch still waiting stay.
  expect((await box.schedules.list()).map(({ name }) => name).sort()).toEqual([
    'standing',
    'watch',
  ]);

  await box.disk.write('/tmp/DELIVERED', '');
  await box.fire('watch', { dmOwner: 'delivered', ifFile: '/tmp/DELIVERED' });
  await box.settle();
  expect(box.sent.at(-1)).toBe(`${owner}: delivered`);
  expect((await box.schedules.list()).map(({ name }) => name)).toEqual([
    'standing',
  ]);

  await box.fire('standing', { wake: 'check the deploy' });
  await box.settle();
  expect(box.wakes.map(({ request }) => request)).toEqual(['check the deploy']);
  box.wakes[0]?.end({ kind: 'done', reply: '' });
  await box.settle();
  await box.stop();
});

test('a schedule that fired late says so, and how late, in its wake or its line', async () => {
  const box = setup();
  await box.schedules.set('remind', { at: '2026-11-09T11:40:00Z' });
  await box.schedules.set('nudge', { at: '2026-11-09T11:40:00Z' });
  const late = { due: '2026-11-09T11:40:00Z', late: true } as const;

  await box.fire('remind', { wake: 'call the dentist' }, late);
  await box.fire('nudge', { dmOwner: 'the twilio thing' }, late);
  await box.settle();
  expect(box.wakes.map(({ request }) => request)).toEqual([
    lateRequest({
      request: 'call the dentist',
      due: '2026-11-09T11:40:00Z',
      now: Temporal.Instant.from('2026-11-09T15:00:00Z'),
    }),
  ]);
  expect(box.wakes[0]?.request).toContain(
    'It was due at 2026-11-09T11:40:00Z, and it is 2026-11-09T15:00:00Z now: 3h20m late'
  );
  expect(box.sent).toEqual([
    `${owner}: (Late: this was due at 2026-11-09T11:40:00Z, 3h20m ago.)\n\nthe twilio thing`,
  ]);
  expect(await box.logged(logs.schedules)).toContainEqual(
    expect.objectContaining({ name: 'remind', late: true })
  );
  box.wakes[0]?.end({ kind: 'done', reply: '' });
  await box.stop();
});

/** A trace that records each span: its name, the parent it was given, and what was set on it. */
const recordingTrace = () => {
  const spans: {
    name: string;
    parent: string | undefined;
    attributes: Record<string, string | number | boolean>;
  }[] = [];
  const trace: Trace = async (name, run, parent) => {
    const span = { name, parent, attributes: {} };
    spans.push(span);
    return run({
      set: (key, value) => {
        span.attributes = { ...span.attributes, [key]: value };
      },
      traceparent: () =>
        `00-${'1'.repeat(32)}-${String(spans.indexOf(span) + 1).padStart(16, '0')}-01`,
    });
  };
  return { trace, spans };
};

test('the job scan, or a check on a job, is left to the later area', async () => {
  const box = setup();
  await box.schedules.set('quiet-job-1', { at: '2026-11-09T15:00:00Z' });

  await box.fire('jobs-scan', undefined);
  await box.fire('quiet-job-1', undefined);
  await box.settle();
  expect(box.wakes).toEqual([]);
  await box.stop();
});

test('the restart check restarts onto a landing once nothing runs, logging its decisions in the heartbeat log and not a line a minute', async () => {
  const restarts: string[] = [];
  const running = { wakes: '1 wake running' as string | undefined };
  const box = setup(passthrough, {
    restart: async () => {
      restarts.push('restart');
    },
    busy: [async () => running.wakes],
    // Started well before the landing, so the guard doesn't hold it.
    startedAt: Temporal.Instant.from('2026-11-09T14:00:00Z'),
  });
  await box.disk.write(
    box.heartbeat.paths.restart,
    JSON.stringify({
      pending: {
        sha: 'b'.repeat(40),
        branch: 'feat',
        since: '2026-11-09T14:59:00Z',
        at: '2026-11-09T14:59:00Z',
      },
    })
  );

  await box.fire(restartCheck);
  await box.settle();
  expect(restarts).toEqual([]);
  running.wakes = undefined;
  await box.fire(restartCheck);
  await box.settle();
  expect(restarts).toEqual(['restart']);
  expect(await box.logged(logs.heartbeat)).toEqual([
    expect.objectContaining({
      line: 'restart: onto bbbbbbbbbbbb waits: 1 wake running',
    }),
    expect.objectContaining({
      line: 'restart: onto bbbbbbbbbbbb, nothing running',
    }),
  ]);
  expect(await box.logged(logs.schedules)).toEqual([]);
  expect(box.wakes).toEqual([]);
  await box.stop();
});

test('unsupervised, the restart check does nothing', async () => {
  const box = setup();
  await box.disk.write(
    box.heartbeat.paths.restart,
    JSON.stringify({
      pending: {
        sha: 'b'.repeat(40),
        branch: 'feat',
        since: '2026-11-09T14:59:00Z',
        at: '2026-11-09T14:59:00Z',
      },
    })
  );
  await box.fire(restartCheck);
  await box.settle();
  expect(await box.logged(logs.heartbeat)).toEqual([]);
  await box.stop();
});

test('a wake whose schedule names no trace, or a malformed one, still runs, in a trace of its own', async () => {
  const recording = recordingTrace();
  const box = setup(recording.trace);
  await box.schedules.set('standing', { every: '10m' });

  await box.fire('standing', { wake: 'check', traceparent: 'not-a-trace' });
  await box.settle();
  expect(box.wakes.map(({ request }) => request)).toEqual(['check']);
  box.wakes[0]?.end({ kind: 'done', reply: '' });
  await box.settle();

  const [wake] = recording.spans.filter(
    ({ name }) => name === 'agent.scheduled_wake'
  );
  expect(wake?.parent).toBeUndefined();
  expect(wake?.attributes['agent.task_id']).toBeUndefined();
  expect(wake?.attributes['agent.schedule.outcome']).toBe('done');
  await box.stop();
});

test('a failed scheduled wake marks its span failed with the category only', async () => {
  const failed: string[] = [];
  const recording = recordingTrace();
  const trace: Trace = (name, run, parent) =>
    recording.trace(
      name,
      (span) => run({ ...span, fail: (category) => failed.push(category) }),
      parent
    );
  const box = setup(trace);
  await box.schedules.set('standing', { every: '10m' });
  await box.fire('standing', { wake: 'do it' });
  await box.settle();
  box.wakes[0]?.end({ kind: 'failed', error: 'the secret text of an error' });
  await box.settle();
  expect(failed).toEqual(['error']);
  await box.stop();
});

const hello = {
  fallback: 'Hi, I am your new agent.',
  tries: 2,
  deliveredFile: '/state/memory/identity/introduced',
} as const;

/** A trace that records each span, and the category of each failed one. */
const failingTrace = () => {
  const failed: string[] = [];
  const recording = recordingTrace();
  const trace: Trace = (name, run, parent) =>
    recording.trace(
      name,
      (span) => run({ ...span, fail: (category) => failed.push(category) }),
      parent
    );
  return { trace, spans: recording.spans, failed };
};

/** The schedule's next firing as the scheduler holds it: when, and which try. */
const pending = async (box: ReturnType<typeof setup>) =>
  (await box.schedules.list()).map(({ name, schedule }) => ({
    name,
    at: 'at' in schedule ? schedule.at : undefined,
    attempt: (schedule.data as { owesOwnerDm?: { attempt: number } })
      .owesOwnerDm?.attempt,
  }));

test('a wake that owes the owner a DM and posts it is done, and its schedule leaves', async () => {
  const recording = recordingTrace();
  const box = setup(recording.trace);
  await box.schedules.set('introduce', { at: '2026-11-09T15:00:00Z' });
  await box.fire('introduce', {
    wake: 'say hello',
    owesOwnerDm: { ...hello, attempt: 1 },
  });
  await box.settle();
  box.wakes[0]?.dmOwner();
  box.wakes[0]?.end({ kind: 'done', reply: '' });
  await box.settle();

  expect(await box.schedules.list()).toEqual([]);
  expect(box.sent).toEqual([]);
  expect(await box.disk.read(hello.deliveredFile)).toBe(
    '2026-11-09T15:00:00Z\n'
  );
  const [wake] = recording.spans.filter(
    ({ name }) => name === 'agent.scheduled_wake'
  );
  expect(wake?.attributes).toMatchObject({
    'agent.schedule.outcome': 'done',
    'agent.schedule.owner_dm': 'posted',
    'agent.schedule.attempt': 1,
  });
  await box.stop();
});

test('a wake that owes the owner a DM has its next try set before it runs, so a restart mid-wake still leaves one', async () => {
  const box = setup();
  await box.schedules.set('introduce', { at: '2026-11-09T15:00:00Z' });
  await box.fire('introduce', {
    wake: 'say hello',
    owesOwnerDm: { ...hello, attempt: 1 },
  });
  await box.settle();
  // Still running: the next try waits until after any wake could have ended.
  expect(await pending(box)).toEqual([
    { name: 'introduce', at: '2026-11-09T17:01:00Z', attempt: 2 },
  ]);
  box.wakes[0]?.dmOwner();
  box.wakes[0]?.end({ kind: 'done', reply: '' });
  await box.settle();
  expect(await pending(box)).toEqual([]);
  await box.stop();
});

test('a wake that owes the owner a DM and ends without one is not done: it is tried again, then the owner gets the fallback with no model', async () => {
  const traced = failingTrace();
  const box = setup(traced.trace);
  await box.schedules.set('introduce', { at: '2026-11-09T15:00:00Z' });
  await box.fire('introduce', {
    wake: 'say hello',
    owesOwnerDm: { ...hello, attempt: 1 },
  });
  await box.settle();
  // The wake says it is done, but nothing reached the owner.
  box.wakes[0]?.end({ kind: 'done', reply: '' });
  await box.settle();
  expect(await pending(box)).toEqual([
    { name: 'introduce', at: '2026-11-09T15:01:00Z', attempt: 2 },
  ]);

  // The last try fails outright: the fallback is next, in a minute.
  const [second] = await box.schedules.list();
  await box.fire('introduce', second?.schedule.data);
  await box.settle();
  box.wakes[1]?.end({ kind: 'failed', error: 'the model was unreachable' });
  await box.settle();
  expect(await pending(box)).toEqual([
    { name: 'introduce', at: '2026-11-09T15:01:00Z', attempt: 3 },
  ]);
  expect(box.sent.filter((line) => line.startsWith(owner))).toEqual([]);
  expect(await box.disk.exists(hello.deliveredFile)).toBe(false);

  const [last] = await box.schedules.list();
  await box.fire('introduce', last?.schedule.data);
  await box.settle();
  expect(box.wakes).toHaveLength(2);
  expect(box.sent.filter((line) => line.startsWith(owner))).toEqual([
    `${owner}: ${hello.fallback}`,
  ]);
  expect(await box.disk.exists(hello.deliveredFile)).toBe(true);
  expect(await box.schedules.list()).toEqual([]);

  expect(
    traced.spans
      .filter(({ name }) => name === 'agent.scheduled_wake')
      .map(({ attributes }) => attributes)
  ).toEqual([
    expect.objectContaining({
      'agent.schedule.outcome': 'done',
      'agent.schedule.owner_dm': 'none',
      'agent.schedule.attempt': 1,
    }),
    expect.objectContaining({
      'agent.schedule.outcome': 'failed',
      'agent.schedule.owner_dm': 'none',
      'agent.schedule.attempt': 2,
    }),
  ]);
  expect(
    traced.spans.filter(({ name }) => name === 'agent.schedule.owner_fallback')
  ).toHaveLength(1);
  expect(traced.failed).toEqual(['error']);
  await box.stop();
});

test('when Macro fails the check after the wake, the try set before it stands, and a fallback that cannot be sent is tried again', async () => {
  const traced = failingTrace();
  const box = setup(traced.trace);
  await box.schedules.set('introduce', { at: '2026-11-09T15:00:00Z' });
  await box.fire('introduce', {
    wake: 'say hello',
    owesOwnerDm: { ...hello, attempt: 2 },
  });
  await box.settle();
  box.macro.down = true;
  box.wakes[0]?.end({ kind: 'done', reply: '' });
  await box.settle();
  expect(await pending(box)).toEqual([
    { name: 'introduce', at: '2026-11-09T17:01:00Z', attempt: 3 },
  ]);
  expect(traced.failed).toEqual(['owner_dm_check']);

  const [fallback] = await box.schedules.list();
  await box.fire('introduce', fallback?.schedule.data);
  await box.settle();
  expect(await pending(box)).toEqual([
    { name: 'introduce', at: '2026-11-09T15:01:00Z', attempt: 3 },
  ]);
  expect(traced.failed).toEqual(['owner_dm_check', 'owner_fallback_send']);

  box.macro.down = false;
  const [again] = await box.schedules.list();
  await box.fire('introduce', again?.schedule.data);
  await box.settle();
  expect(box.sent.filter((line) => line.startsWith(owner))).toEqual([
    `${owner}: ${hello.fallback}`,
  ]);
  expect(await box.schedules.list()).toEqual([]);
  await box.stop();
});

test('a wake that owes the owner a DM they already have is not run again, and its schedule leaves', async () => {
  const box = setup();
  await box.disk.write(hello.deliveredFile, '2026-11-09T14:59:00Z\n');
  await box.schedules.set('introduce', { at: '2026-11-09T15:00:00Z' });
  await box.fire('introduce', {
    wake: 'say hello',
    owesOwnerDm: { ...hello, attempt: 3 },
  });
  await box.settle();
  expect(box.wakes).toEqual([]);
  expect(box.sent.filter((line) => line.startsWith(owner))).toEqual([]);
  expect(await box.schedules.list()).toEqual([]);
  await box.stop();
});
