import { expect, test } from 'bun:test';
import type { Woke } from '@macro-inc/muppet/core/agent';
import type { Trace } from '../../../agent/claude.ts';
import { haltedError } from '../../../agent/halted.ts';
import { memoryDisk } from '../../../context/test/fakes.ts';
import {
  handleBroadcast,
  resumeAtBoot,
  wakeForNotice,
} from '../../../events/handlers/broadcast.ts';
import { pulledBroadcasts } from '../../../events/sources/broadcast.ts';
import { type Delivery, initialState, type Notice } from '../broadcast.ts';
import type { Broadcasts } from '../harness.ts';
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
  const trace: Trace = (name, run) => {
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

const quietLog = { event: async () => undefined };

test('the harness is asked through the relay: a long poll, then an acknowledgement', async () => {
  const seen: string[] = [];
  const harness = harnessBroadcasts({
    relay: async () => ({ url: 'http://127.0.0.1:9/', token: 'cap' }),
    fetch: async (request) => {
      seen.push(
        `${request.method} ${request.url} ${request.headers.get('authorization')} ${await request.text()}`
      );
      return request.url.endsWith('/pull')
        ? Response.json({
            broadcasts: [
              delivery(1, 'notice', 'Hello from staff.'),
              { ...delivery(2, 'stop'), kind: 'somethingNew' },
            ],
          })
        : new Response(null, { status: 204 });
    },
  });
  const pulled = await harness.pull(25_000);
  expect(pulled.deliveries.map(({ seq }) => seq)).toEqual([1]);
  expect(pulled.unreadable).toBe(1);
  await harness.ack(['0190e3b0-0000-7000-8000-000000000001']);
  await harness.ack([]);
  expect(seen).toEqual([
    'POST http://127.0.0.1:9/brain/broadcasts/pull Bearer cap {"wait_ms":25000}',
    'POST http://127.0.0.1:9/brain/broadcasts/ack Bearer cap {"ids":["0190e3b0-0000-7000-8000-000000000001"]}',
  ]);
  const refused = harnessBroadcasts({
    relay: async () => ({ url: 'http://127.0.0.1:9', token: 'cap' }),
    fetch: async () =>
      Response.json({ error: { type: 'unauthorized' } }, { status: 401 }),
  });
  await expect(refused.pull(25_000)).rejects.toThrow(
    'broadcasts: pull answered 401 unauthorized'
  );
});

test('deliveries come one at a time, and a failed pull waits longer each time, up to 30 s', async () => {
  const slept: number[] = [];
  const log: unknown[] = [];
  let pulls = 0;
  const { spans, trace } = recordingTrace();
  const deliveries = pulledBroadcasts({
    broadcast: {
      harness: {
        pull: async () => {
          pulls += 1;
          if (pulls <= 7) throw new Error('harness away');
          if (pulls === 8)
            return {
              deliveries: [delivery(1, 'stop'), delivery(2, 'notice', 'x')],
              unreadable: 0,
            };
          if (pulls === 9) throw new Error('away again');
          return { deliveries: [delivery(3, 'resume')], unreadable: 0 };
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
  expect((await deliveries.next()).value?.seq).toBe(1);
  expect(slept).toEqual([1000, 2000, 4000, 8000, 16000, 30000, 30000]);
  expect((await deliveries.next()).value?.seq).toBe(2);
  expect(pulls).toBe(8);
  // A good pull starts the wait over.
  expect((await deliveries.next()).value?.seq).toBe(3);
  expect(slept.at(-1)).toBe(1000);
  expect(spans.map(({ name }) => name)).toEqual(
    Array(10).fill('agent.broadcast.poll')
  );
  expect(spans[7]?.attributes['agent.broadcast.deliveries']).toBe(2);
  expect(log).toHaveLength(8);
});

/** The handlers' ports over one disk, recording the order things happen in. */
const handling = (initial: Readonly<Record<string, string>> = {}) => {
  const order: string[] = [];
  const disk = memoryDisk(initial);
  const stop = stopFlag();
  const woken: Notice[] = [];
  const harness: Broadcasts = {
    pull: async () => ({ deliveries: [], unreadable: 0 }),
    ack: async (ids) => {
      order.push(`ack ${ids.join(',')}`);
    },
  };
  const { spans, trace } = recordingTrace();
  const recorded = {
    ...disk,
    write: async (path: string, text: string) => {
      const { lastSeq, pending } = JSON.parse(text);
      order.push(`write ${lastSeq} pending ${pending.length}`);
      await disk.write(path, text);
    },
  };
  const broadcast = {
    harness,
    stop,
    store: stateStore({ disk: recorded, file }),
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
  broadcast: context.broadcast,
  wake: async (): Promise<Woke> => woke,
});

test('a stop is written, then set, then acknowledged; a notice in it waits for the resume', async () => {
  const { order, disk, stop, woken, spans, context } = handling();
  let ended = 0;
  stop.onStop(() => {
    ended += 1;
  });
  await handleBroadcast(delivery(1, 'stop'), context);
  expect(order).toEqual([
    'write 1 pending 0',
    'ack 0190e3b0-0000-7000-8000-000000000001',
  ]);
  expect(stop.stopped()).toBe(true);
  expect(ended).toBe(1);
  expect((await readState(disk, file)).stopped).toBe(true);

  await handleBroadcast(delivery(2, 'notice', 'Rotate your keys.'), context);
  expect(woken).toEqual([]);

  await handleBroadcast(delivery(3, 'resume'), context);
  expect(stop.stopped()).toBe(false);
  expect(woken.map(({ text }) => text)).toEqual(['Rotate your keys.']);
  expect(order.slice(-3)).toEqual([
    'write 3 pending 1',
    'wake 2',
    'ack 0190e3b0-0000-7000-8000-000000000003',
  ]);
  // Still pending until its wake has run.
  expect((await readState(disk, file)).pending.map(({ seq }) => seq)).toEqual([
    2,
  ]);
  const [notice] = woken;
  if (notice !== undefined)
    await wakeForNotice(notice, waking(context, { kind: 'done', reply: 'ok' }));
  expect(await readState(disk, file)).toEqual({
    lastSeq: 3,
    stopped: false,
    pending: [],
  });
  // Ids, kinds, seqs and outcomes only: never the text.
  expect(spans.slice(0, 3).map(({ attributes }) => attributes)).toEqual([
    {
      'agent.broadcast.id': '0190e3b0-0000-7000-8000-000000000001',
      'agent.broadcast.kind': 'stop',
      'agent.broadcast.seq': 1,
      'agent.broadcast.outcome': 'stopped',
      'agent.broadcast.woken': 0,
      'agent.broadcast.pending': 0,
    },
    {
      'agent.broadcast.id': '0190e3b0-0000-7000-8000-000000000002',
      'agent.broadcast.kind': 'notice',
      'agent.broadcast.seq': 2,
      'agent.broadcast.outcome': 'kept',
      'agent.broadcast.woken': 0,
      'agent.broadcast.pending': 1,
    },
    {
      'agent.broadcast.id': '0190e3b0-0000-7000-8000-000000000003',
      'agent.broadcast.kind': 'resume',
      'agent.broadcast.seq': 3,
      'agent.broadcast.outcome': 'resumed',
      'agent.broadcast.woken': 1,
      'agent.broadcast.pending': 1,
    },
  ]);
});

test('a stop that lands before a queued notice wakes leaves it pending, and the resume wakes it', async () => {
  const { disk, stop, woken, context } = handling();
  await handleBroadcast(delivery(1, 'notice', 'Read this.'), context);
  expect(woken.map(({ seq }) => seq)).toEqual([1]);
  await handleBroadcast(delivery(2, 'stop'), context);
  // The queued notice's wake starts now, and `halted` refuses it.
  const [queued] = woken;
  if (queued !== undefined)
    await wakeForNotice(
      queued,
      waking(context, { kind: 'failed', error: haltedError })
    );
  expect((await readState(disk, file)).pending.map(({ seq }) => seq)).toEqual([
    1,
  ]);
  await handleBroadcast(delivery(3, 'resume'), context);
  expect(stop.stopped()).toBe(false);
  expect(woken.map(({ seq }) => seq)).toEqual([1, 1]);
  // A wake that ran and failed for another reason is not woken again.
  if (queued !== undefined)
    await wakeForNotice(
      queued,
      waking(context, { kind: 'failed', error: 'timed out after 1ms' })
    );
  expect((await readState(disk, file)).pending).toEqual([]);
});

test('a restart wakes the notices whose wake never ran, unless stopped', async () => {
  const pendingNotice = {
    id: '0190e3b0-0000-7000-8000-000000000004',
    seq: 4,
    text: 'Read this.',
    sentAt: '2026-12-01T10:00:00Z',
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

test('after a restart the state on disk is the fence: an old stop is only acknowledged', async () => {
  const { order, stop, context } = handling({
    [file]: JSON.stringify({ ...initialState, lastSeq: 6 }),
  });
  await handleBroadcast(delivery(5, 'stop'), context);
  expect(stop.stopped()).toBe(false);
  expect(order).toEqual(['ack 0190e3b0-0000-7000-8000-000000000005']);
});

test('a delivery whose state could not be written is not acknowledged, so it comes back', async () => {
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
      }),
    },
  };
  await expect(handleBroadcast(delivery(1, 'stop'), failing)).rejects.toThrow(
    'disk full'
  );
  expect(order).toEqual([]);
  expect(stop.stopped()).toBe(false);
});

test("a notice's wake says it is from Macro staff, and its span keeps no text", async () => {
  const requests: string[] = [];
  const { context } = handling();
  const { spans, trace } = recordingTrace();
  await wakeForNotice(
    {
      id: '0190e3b0-0000-7000-8000-000000000001',
      seq: 1,
      text: 'Stop posting in #general.',
      sentAt: '2026-12-01T10:00:00Z',
    },
    {
      trace,
      broadcast: context.broadcast,
      wake: async (request): Promise<Woke> => {
        requests.push(request);
        return { kind: 'done', reply: 'ok' };
      },
    }
  );
  expect(requests[0]).toContain('Macro staff');
  expect(requests[0]).toEndWith('Stop posting in #general.');
  expect(spans).toEqual([
    {
      name: 'agent.broadcast.wake',
      attributes: {
        'agent.broadcast.id': '0190e3b0-0000-7000-8000-000000000001',
        'agent.broadcast.seq': 1,
        'agent.broadcast.wake.outcome': 'done',
      },
    },
  ]);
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
