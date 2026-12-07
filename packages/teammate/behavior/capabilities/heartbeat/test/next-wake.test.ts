import { expect, test } from 'bun:test';
import {
  type Fired,
  memoryStore,
  scheduler,
} from '@macro-inc/muppet/utilities/schedules';
import { fixedClock } from '../../../context/test/fakes.ts';
import { logs } from '../config.ts';
import { nextWakeReporter, wakesComputer } from '../next-wake.ts';
import { restartCheck, tick } from '../schedules.ts';

/** Lets everything already resolved run. */
const settle = async (): Promise<void> => {
  for (let turn = 0; turn < 10; turn += 1)
    await new Promise<void>((resolve) => setImmediate(resolve));
};

test('a change of next wake reaches the port once, however many passes see it', async () => {
  const reported: (string | null)[] = [];
  const stop = new AbortController();
  const schedules = scheduler({
    store: memoryStore(),
    clock: fixedClock('2026-11-09T09:00:00Z'),
    tz: 'UTC',
    signal: stop.signal,
    nextWake: nextWakeReporter({
      reportNextWake: async (at) => {
        reported.push(at);
        return true;
      },
      log: { event: async () => undefined },
    }),
  });
  await schedules.set('remind', { at: '2026-11-09T09:01:30Z' });

  // The loop sleeps at most 30s, so several passes see 09:01:30 before it fires.
  const got: Fired[] = [];
  for await (const firing of schedules.fired) {
    got.push(firing);
    break;
  }
  stop.abort();
  await settle();
  expect(got.map(({ name }) => name)).toEqual(['remind']);
  expect(reported).toEqual(['2026-11-09T09:01:30Z']);
});

test('a report that fails is logged and sent again while it is still the latest', async () => {
  const attempts: (string | null)[] = [];
  const logged: object[] = [];
  const retries: (() => void)[] = [];
  let failing = true;
  const { tell: listener } = nextWakeReporter({
    reportNextWake: async (at) => {
      attempts.push(at);
      if (failing) throw new Error('control plane down');
      return true;
    },
    log: {
      event: async (stream, entry) => {
        if (stream === logs.schedules) logged.push(entry);
      },
    },
    after: (_ms, run) => {
      retries.push(run);
    },
  });

  listener('2026-11-09T09:01:30Z');
  await settle();
  expect(logged).toEqual([
    {
      nextWake: '2026-11-09T09:01:30Z',
      reportFailed: 'Error: control plane down',
    },
  ]);

  // Back up: the retry gets it there, unchanged.
  failing = false;
  retries.shift()?.();
  await settle();
  expect(attempts).toEqual(['2026-11-09T09:01:30Z', '2026-11-09T09:01:30Z']);

  // A retry of a value superseded since isn't sent.
  failing = true;
  listener(undefined);
  await settle();
  failing = false;
  listener('2026-11-09T10:00:00Z');
  await settle();
  retries.shift()?.();
  await settle();
  expect(attempts).toEqual([
    '2026-11-09T09:01:30Z',
    '2026-11-09T09:01:30Z',
    null,
    '2026-11-09T10:00:00Z',
  ]);
});

test('reports go one at a time, in order, and one superseded before its turn is skipped', async () => {
  const sent: (string | null)[] = [];
  const gate = Promise.withResolvers<void>();
  const { tell: listener } = nextWakeReporter({
    reportNextWake: async (at) => {
      sent.push(at);
      if (at === '2026-11-09T09:00:00Z') await gate.promise;
      return true;
    },
    log: { event: async () => undefined },
  });
  listener('2026-11-09T09:00:00Z');
  await settle();
  listener('2026-11-09T09:30:00Z');
  listener('2026-11-09T10:00:00Z');
  gate.resolve();
  await settle();
  expect(sent).toEqual(['2026-11-09T09:00:00Z', '2026-11-09T10:00:00Z']);
});

test("the heartbeat's tick never wakes the computer; what acts does", () => {
  expect(wakesComputer(tick)).toBe(false);
  expect(wakesComputer(restartCheck)).toBe(false);
  for (const name of ['remind-standup', 'job-resume-j1', 'watch-inbox'])
    expect(wakesComputer(name)).toBe(true);
});

test('once no Macro computer runs the agent, nothing more is reported', async () => {
  const sent: (string | null)[] = [];
  const logged: object[] = [];
  const { tell } = nextWakeReporter({
    reportNextWake: async (at) => {
      sent.push(at);
      return false;
    },
    log: {
      event: async (_stream, entry) => {
        logged.push(entry);
      },
    },
  });
  tell('2026-11-09T09:00:00Z');
  await settle();
  tell('2026-11-09T10:00:00Z');
  await settle();
  expect(sent).toEqual(['2026-11-09T09:00:00Z']);
  expect(logged).toEqual([
    {
      nextWake: '2026-11-09T09:00:00Z',
      unrecorded: 'no Macro computer runs it',
    },
  ]);
});

test('a log that fails still lets later reports go', async () => {
  const sent: (string | null)[] = [];
  let failing = true;
  const { tell } = nextWakeReporter({
    reportNextWake: async (at) => {
      sent.push(at);
      if (failing) throw new Error('control plane down');
      return true;
    },
    log: {
      event: async () => {
        throw new Error('disk full');
      },
    },
    after: () => {},
  });
  const complaints: string[] = [];
  const complain = console.error;
  console.error = (line: string) => {
    complaints.push(line);
  };
  try {
    tell('2026-11-09T09:00:00Z');
    await settle();
    failing = false;
    tell('2026-11-09T10:00:00Z');
    await settle();
  } finally {
    console.error = complain;
  }
  expect(sent).toEqual(['2026-11-09T09:00:00Z', '2026-11-09T10:00:00Z']);
  expect(complaints).toHaveLength(1);
});
