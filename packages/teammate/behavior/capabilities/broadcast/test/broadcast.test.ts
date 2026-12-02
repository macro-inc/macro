import { expect, test } from 'bun:test';
import type { Woke } from '@macro-inc/muppet/core/agent';
import { haltedError } from '../../../agent/halted.ts';
import type { Base } from '../../../context/index.ts';
import { memoryDisk } from '../../../context/test/fakes.ts';
import {
  handlePull,
  resumeAtBoot,
  showNotice,
  wakeForNotice,
} from '../../../events/handlers/broadcast.ts';
import { pulledBroadcasts } from '../../../events/sources/broadcast.ts';
import {
  type Delivery,
  initialState,
  type Notice,
  noticeWake,
} from '../broadcast.ts';
import type { Broadcasts, Pull } from '../harness.ts';
import { harnessBroadcasts } from '../harness.ts';
import { readState, stateStore } from '../state.ts';
import { stopFlag } from '../stop.ts';

const file = '/agent/state/run/broadcast/state.json';

const delivery = (
  seq: number,
  kind: Delivery['kind'],
  text = ''
): Delivery => ({
  id: `0190e3b0-0000-7000-8000-00000000000${seq}`,
  seq,
  kind,
  text,
  sentAt: '2026-12-01T10:00:00Z',
});

/** A trace that keeps each span's name and attributes. */
const recordingTrace = () => {
  const spans: { name: string; attributes: Record<string, unknown> }[] = [];
  const trace: Base['trace'] = (name, run) => {
    const attributes: Record<string, unknown> = {};
    spans.push({ name, attributes });
    return run({
      set: (key, value) => {
        attributes[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  return { spans, trace };
};

const quietLog: Pick<Base['log'], 'event'> = {
  event: async () => undefined,
};

test("the harness is asked with the agent's own key: a long poll, then an acknowledgement", async () => {
  const seen: string[] = [];
  const harness = harnessBroadcasts({
    brain: async () => ({
      url: 'https://egress.example/brain/',
      apiKey: 'mak_real_key',
    }),
    fetch: async (request) => {
      seen.push(
        `${request.method} ${request.url} ${request.headers.get('authorization')} ${await request.text()}`
      );
      return request.url.endsWith('/pull')
        ? Response.json({
            broadcasts: [
              delivery(1, 'notice', 'Hello from staff.'),
              { ...delivery(2, 'stop'), kind: 'somethingNew' },
              { seq: 3 },
            ],
            standing: { kind: 'stop', seq: 2 },
          })
        : new Response(null, { status: 204 });
    },
  });
  const pulled = await harness.pull(25_000);
  expect(pulled.deliveries.map(({ seq }) => seq)).toEqual([1]);
  // One with an id is acknowledged though unread; one with none can't be.
  expect(pulled.unreadable).toEqual(['0190e3b0-0000-7000-8000-000000000002']);
  expect(pulled.received).toBe(3);
  expect(pulled.standing).toEqual({ kind: 'stop', seq: 2 });
  await harness.ack(['0190e3b0-0000-7000-8000-000000000001']);
  await harness.ack([]);
  expect(seen).toEqual([
    'POST https://egress.example/brain/broadcasts/pull Bearer mak_real_key {"wait_ms":25000}',
    'POST https://egress.example/brain/broadcasts/ack Bearer mak_real_key {"ids":["0190e3b0-0000-7000-8000-000000000001"]}',
  ]);
  // More than one acknowledgement takes goes in batches.
  seen.length = 0;
  await harness.ack(Array.from({ length: 150 }, (_, at) => `id-${at}`));
  expect(
    seen.map(
      (line) => JSON.parse(line.split(' ').slice(4).join(' ')).ids.length
    )
  ).toEqual([100, 50]);
  const refused = harnessBroadcasts({
    brain: async () => ({ url: 'https://egress.example/brain', apiKey: 'k' }),
    fetch: async () =>
      Response.json({ error: { type: 'unauthorized' } }, { status: 401 }),
  });
  await expect(refused.pull(25_000)).rejects.toThrow(
    'broadcasts: pull answered 401 unauthorized'
  );
});

const pull = (
  deliveries: readonly Delivery[],
  standing: Pull['standing'] = null,
  unreadable: readonly string[] = []
): Pull => ({
  deliveries,
  unreadable,
  standing,
  received: deliveries.length + unreadable.length,
});

test('pulls come one at a time, and one that failed or held nothing readable waits longer each time, up to 30 s', async () => {
  const slept: number[] = [];
  const log: unknown[] = [];
  let pulls = 0;
  const { spans, trace } = recordingTrace();
  const pulled = pulledBroadcasts({
    broadcast: {
      harness: {
        pull: async () => {
          pulls += 1;
          if (pulls <= 7) throw new Error('harness away');
          if (pulls === 8)
            return pull([delivery(1, 'notice', 'x')], { kind: 'stop', seq: 1 });
          if (pulls <= 10) return pull([], null, ['unreadable-id']);
          return pull([delivery(2, 'notice', 'y')]);
        },
        ack: async () => undefined,
      },
    },
    clock: {
      sleep: async (milliseconds) => {
        slept.push(milliseconds);
      },
    },
    trace,
    log: {
      event: async (_stream, entry) => {
        log.push(entry);
      },
    },
  });
  expect((await pulled.next()).value?.deliveries[0]?.seq).toBe(1);
  expect(slept).toEqual([1000, 2000, 4000, 8000, 16000, 30000, 30000]);
  // A good pull starts the wait over; one with only unreadable items waits.
  expect((await pulled.next()).value?.unreadable).toEqual(['unreadable-id']);
  expect((await pulled.next()).value?.unreadable).toEqual(['unreadable-id']);
  expect((await pulled.next()).value?.deliveries[0]?.seq).toBe(2);
  expect(slept.slice(7)).toEqual([1000, 2000]);
  expect(spans.map(({ name }) => name)).toEqual(
    Array(11).fill('agent.broadcast.poll')
  );
  expect(spans[7]?.attributes['agent.broadcast.standing']).toBe('stop');
  expect(log).toHaveLength(7);
});

/** The handlers' ports over one disk, recording the order things happen in. */
const handling = (initial: Readonly<Record<string, string>> = {}) => {
  const order: string[] = [];
  const disk = memoryDisk(initial);
  const stop = stopFlag();
  const woken: Notice[] = [];
  const harness: Broadcasts = {
    pull: async () => pull([]),
    ack: async (ids) => {
      order.push(`ack ${ids.join(',')}`);
    },
  };
  const { spans, trace } = recordingTrace();
  const recorded = {
    ...disk,
    write: async (path: string, text: string) => {
      const { lastSeq, stopped, pending } = JSON.parse(text);
      order.push(
        `write ${lastSeq} ${stopped ? 'stopped' : 'working'} pending ${pending.length}`
      );
      await disk.write(path, text);
    },
  };
  const broadcast = {
    harness,
    stop,
    store: stateStore({ disk: recorded, file, log: quietLog }),
    wake: async (notice: Notice) => {
      order.push(`wake ${notice.seq}`);
      woken.push(notice);
    },
  };
  const context = { trace, log: quietLog, broadcast };
  return { order, disk, stop, woken, spans, context };
};

/** A wake that answers as the agent would: done, or refused by `halted`. */
const waking = (
  context: ReturnType<typeof handling>['context'],
  woke: Woke
) => ({
  trace: context.trace,
  log: context.log,
  broadcast: context.broadcast,
  wake: async (): Promise<Woke> => woke,
});

test('the standing stop is written, then set, then the pull acknowledged; a notice in it waits for the resume', async () => {
  const { order, disk, stop, woken, spans, context } = handling();
  let ended = 0;
  stop.onStop(() => {
    ended += 1;
  });
  await handlePull(
    pull([delivery(1, 'stop')], { kind: 'stop', seq: 1 }),
    context
  );
  expect(order).toEqual([
    'write 0 stopped pending 0',
    'ack 0190e3b0-0000-7000-8000-000000000001',
  ]);
  expect(stop.stopped()).toBe(true);
  expect(ended).toBe(1);
  expect((await readState({ disk, file, log: quietLog })).stopped).toBe(true);

  await handlePull(
    pull([delivery(2, 'notice', 'Rotate your keys.')], {
      kind: 'stop',
      seq: 1,
    }),
    context
  );
  expect(woken).toEqual([]);

  await handlePull(
    pull([delivery(3, 'resume')], { kind: 'resume', seq: 3 }),
    context
  );
  expect(stop.stopped()).toBe(false);
  expect(woken.map(({ text }) => text)).toEqual(['Rotate your keys.']);
  expect(order.slice(-3)).toEqual([
    'write 2 working pending 1',
    'wake 2',
    'ack 0190e3b0-0000-7000-8000-000000000003',
  ]);
  // Still pending until its wake has run.
  expect(
    (await readState({ disk, file, log: quietLog })).pending.map(
      ({ seq }) => seq
    )
  ).toEqual([2]);
  const [notice] = woken;
  if (notice !== undefined)
    await wakeForNotice(
      noticeWake(notice),
      waking(context, { kind: 'done', reply: 'ok' })
    );
  expect(await readState({ disk, file, log: quietLog })).toEqual({
    lastSeq: 2,
    stopped: false,
    pending: [],
  });
  // Ids, kinds, seqs, outcomes and counts only: never the text.
  expect(
    spans.map(
      ({ name, attributes }): Record<string, unknown> => ({
        name,
        ...attributes,
      })
    )
  ).toEqual([
    {
      name: 'agent.broadcast.standing',
      'agent.broadcast.outcome': 'stopped',
      'agent.broadcast.seq': 1,
      'agent.broadcast.woken': 0,
    },
    {
      name: 'agent.broadcast.handle',
      'agent.broadcast.id': '0190e3b0-0000-7000-8000-000000000001',
      'agent.broadcast.kind': 'stop',
      'agent.broadcast.seq': 1,
      'agent.broadcast.outcome': 'standing',
      'agent.broadcast.woken': 0,
      'agent.broadcast.pending': 0,
    },
    {
      name: 'agent.broadcast.handle',
      'agent.broadcast.id': '0190e3b0-0000-7000-8000-000000000002',
      'agent.broadcast.kind': 'notice',
      'agent.broadcast.seq': 2,
      'agent.broadcast.outcome': 'kept',
      'agent.broadcast.woken': 0,
      'agent.broadcast.pending': 1,
    },
    {
      name: 'agent.broadcast.standing',
      'agent.broadcast.outcome': 'resumed',
      'agent.broadcast.seq': 3,
      'agent.broadcast.woken': 1,
    },
    {
      name: 'agent.broadcast.handle',
      'agent.broadcast.id': '0190e3b0-0000-7000-8000-000000000003',
      'agent.broadcast.kind': 'resume',
      'agent.broadcast.seq': 3,
      'agent.broadcast.outcome': 'standing',
      'agent.broadcast.woken': 0,
      'agent.broadcast.pending': 1,
    },
    {
      name: 'agent.broadcast.wake',
      'agent.broadcast.id': '0190e3b0-0000-7000-8000-000000000002',
      'agent.broadcast.wake.outcome': 'done',
    },
  ]);
});

test('a teammate an older stop now matches is stopped, and one no stop matches any more works again', async () => {
  const { stop, context } = handling();
  // A stop sent before, already acknowledged, that now stands for this teammate.
  await handlePull(pull([], { kind: 'stop', seq: 1 }), context);
  expect(stop.stopped()).toBe(true);
  // The stop stopped matching: no standing, and no resume delivered.
  await handlePull(pull([], null), context);
  expect(stop.stopped()).toBe(false);
});

test('a stop that lands before or while a notice wakes leaves it pending, and the resume wakes it', async () => {
  const { disk, stop, woken, context } = handling();
  await handlePull(pull([delivery(1, 'notice', 'Read this.')]), context);
  expect(woken.map(({ seq }) => seq)).toEqual([1]);
  await handlePull(
    pull([delivery(2, 'stop')], { kind: 'stop', seq: 2 }),
    context
  );
  const [queued] = woken;
  // Its wake starts now, and `halted` refuses it.
  if (queued !== undefined)
    await wakeForNotice(
      noticeWake(queued),
      waking(context, { kind: 'failed', error: haltedError })
    );
  // Or it was running, and failed some other way because of the stop.
  if (queued !== undefined)
    await wakeForNotice(
      noticeWake(queued),
      waking(context, { kind: 'failed', error: 'aborted' })
    );
  expect(
    (await readState({ disk, file, log: quietLog })).pending.map(
      ({ seq }) => seq
    )
  ).toEqual([1]);
  await handlePull(
    pull([delivery(3, 'resume')], { kind: 'resume', seq: 3 }),
    context
  );
  expect(stop.stopped()).toBe(false);
  expect(woken.map(({ seq }) => seq)).toEqual([1, 1]);
  // Done, it is no longer pending.
  if (queued !== undefined)
    await wakeForNotice(
      noticeWake(queued),
      waking(context, { kind: 'done', reply: 'ok' })
    );
  expect((await readState({ disk, file, log: quietLog })).pending).toEqual([]);
});

test('a notice whose wake failed (the provider down, the daily cap) stays pending for the next boot, until it has failed three times', async () => {
  const { disk, context } = handling();
  const logged: unknown[] = [];
  const logging = {
    ...context,
    log: {
      event: async (_stream: string, entry: object) => {
        logged.push(entry);
      },
    },
  };
  await handlePull(pull([delivery(1, 'notice', 'Read this.')]), context);
  const woken = { noticeId: '0190e3b0-0000-7000-8000-000000000001' };
  const pending = async () =>
    (await readState({ disk, file, log: quietLog })).pending.map(
      ({ attempts }) => attempts
    );
  await wakeForNotice(
    woken,
    waking(logging, { kind: 'failed', error: 'Error: fetch failed' })
  );
  expect(await pending()).toEqual([1]);
  // The next boot wakes it again.
  const booted: number[] = [];
  await resumeAtBoot(undefined, {
    ...context,
    broadcast: {
      ...context.broadcast,
      wake: async (notice) => {
        booted.push(notice.seq);
      },
    },
  });
  expect(booted).toEqual([1]);
  await wakeForNotice(
    woken,
    waking(logging, { kind: 'failed', error: 'timed out after 1ms' })
  );
  expect(await pending()).toEqual([2]);
  await wakeForNotice(
    woken,
    waking(logging, { kind: 'failed', error: 'Error: fetch failed' })
  );
  expect(await pending()).toEqual([]);
  expect(logged).toEqual([
    {
      id: '0190e3b0-0000-7000-8000-000000000001',
      wake_error: 'Error: fetch failed',
      outcome: 'kept',
    },
    {
      id: '0190e3b0-0000-7000-8000-000000000001',
      wake_error: 'timed out after 1ms',
      outcome: 'kept',
    },
    {
      id: '0190e3b0-0000-7000-8000-000000000001',
      wake_error: 'Error: fetch failed',
      outcome: 'dropped',
    },
  ]);
});

test('a state file that cannot be read fails closed: stopped, and logged', async () => {
  const logged: unknown[] = [];
  const log = {
    event: async (_stream: string, entry: object) => {
      logged.push(entry);
    },
  };
  const disk = memoryDisk({ [file]: '{"lastSeq": "not a number"' });
  expect(await readState({ disk, file, log })).toEqual({
    lastSeq: 0,
    stopped: true,
    pending: [],
  });
  disk.files.set(file, '{"lastSeq": -1, "stopped": false, "pending": []}');
  expect((await readState({ disk, file, log })).stopped).toBe(true);
  expect(logged).toEqual([
    { state_unreadable: file, reason: 'not JSON', read_as: 'stopped' },
    {
      state_unreadable: file,
      reason: 'not a broadcast state',
      read_as: 'stopped',
    },
  ]);
  // No file at all is a teammate never stopped.
  expect((await readState({ disk: memoryDisk(), file, log })).stopped).toBe(
    false
  );
});

test('a restart wakes the notices whose wake never ran, unless stopped', async () => {
  const pendingNotice = {
    id: '0190e3b0-0000-7000-8000-000000000004',
    seq: 4,
    text: 'Read this.',
    sentAt: '2026-12-01T10:00:00Z',
    attempts: 0,
  };
  const running = handling({
    [file]: JSON.stringify({
      lastSeq: 4,
      stopped: false,
      pending: [pendingNotice],
    }),
  });
  await resumeAtBoot(undefined, running.context);
  expect(running.woken).toEqual([pendingNotice]);
  expect(running.stop.stopped()).toBe(false);

  const stopped = handling({
    [file]: JSON.stringify({
      lastSeq: 5,
      stopped: true,
      pending: [pendingNotice],
    }),
  });
  await resumeAtBoot(undefined, stopped.context);
  expect(stopped.woken).toEqual([]);
  expect(stopped.stop.stopped()).toBe(true);
});

test('after a restart the state on disk is the fence: an old notice is only acknowledged, with what could not be read', async () => {
  const { order, woken, context } = handling({
    [file]: JSON.stringify({ ...initialState, lastSeq: 6 }),
  });
  await handlePull(
    pull([delivery(5, 'notice', 'old')], null, ['unreadable-id']),
    context
  );
  expect(woken).toEqual([]);
  expect(order).toEqual([
    'ack 0190e3b0-0000-7000-8000-000000000005,unreadable-id',
  ]);
});

test('a pull whose state could not be written is not acknowledged, so it comes back', async () => {
  const { order, stop, context } = handling();
  const failing = {
    ...context,
    broadcast: {
      ...context.broadcast,
      store: stateStore({
        disk: {
          read: async () => undefined,
          write: async () => {
            throw new Error('disk full');
          },
        },
        file,
        log: quietLog,
      }),
    },
  };
  await expect(
    handlePull(pull([delivery(1, 'stop')], { kind: 'stop', seq: 1 }), failing)
  ).rejects.toThrow('disk full');
  expect(order).toEqual([]);
  expect(stop.stopped()).toBe(false);
});

test("a notice reaches its wake as Macro's system notice: the request and event keep no text, nor does the span", async () => {
  const requests: string[] = [];
  const { context } = handling();
  const { spans, trace } = recordingTrace();
  await handlePull(
    pull([delivery(1, 'notice', 'Stop posting in #general.')]),
    context
  );
  const { notice } = await context.broadcast.store.change((state) => ({
    state,
    notice: state.pending[0],
  }));
  if (notice === undefined) throw new Error('the notice is pending');
  const woken = noticeWake(notice);
  expect(woken).toEqual({ noticeId: '0190e3b0-0000-7000-8000-000000000001' });
  const added: string[] = [];
  await showNotice(
    {
      wake: { event: { name: 'macroNotices', payload: woken } },
      add: (text) => added.push(text),
    },
    context
  );
  await showNotice(
    {
      wake: { event: { name: 'conversations', payload: woken } },
      add: (text) => added.push(text),
    },
    context
  );
  expect(added).toHaveLength(1);
  expect(added[0]).toStartWith('## System notice from Macro (your creator)');
  expect(added[0]).toContain('origin: `macro`');
  expect(added[0]).toContain('2026-12-01T10:00:00Z');
  expect(added[0]).toEndWith('Stop posting in #general.');
  await wakeForNotice(woken, {
    trace,
    log: quietLog,
    broadcast: context.broadcast,
    wake: async (request): Promise<Woke> => {
      requests.push(request);
      return { kind: 'done', reply: 'ok' };
    },
  });
  expect(requests).toEqual(['Read and act on the system notice from Macro.']);
  expect(JSON.stringify(woken)).not.toContain('#general');
  expect(spans).toEqual([
    {
      name: 'agent.broadcast.wake',
      attributes: {
        'agent.broadcast.id': '0190e3b0-0000-7000-8000-000000000001',
        'agent.broadcast.wake.outcome': 'done',
      },
    },
  ]);
  // Once its wake has run, it is no longer pending, and no later wake shows it.
  const after: string[] = [];
  await showNotice(
    {
      wake: { event: { name: 'macroNotices', payload: woken } },
      add: (text) => after.push(text),
    },
    context
  );
  expect(after).toEqual([]);
});

test('the stop tells each listener once, and one that comes while stopped at once', () => {
  const stop = stopFlag();
  const told: string[] = [];
  const unsubscribe = stop.onStop(() => told.push('gone'));
  unsubscribe();
  stop.onStop(() => told.push('running'));
  stop.set(true);
  stop.set(true);
  stop.onStop(() => told.push('late'));
  stop.set(false);
  stop.set(true);
  expect(told).toEqual(['running', 'late']);
});
