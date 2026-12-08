import { expect, test } from 'bun:test';
import { readJson, writeJson } from '../../../context/disk.ts';
import { fixedClock, memoryDisk } from '../../../context/test/fakes.ts';
import { restartLimits } from '../config.ts';
import {
  armIfPending,
  decideRestart,
  type PassPorts,
  type Pending,
  type RestartDecision,
  RestartRecord,
  restartPass,
  restartPending,
  wakesBusy,
} from '../idle-restart.ts';

const at = (text: string): Temporal.Instant => Temporal.Instant.from(text);
const started = '2026-12-03T10:00:00Z';
const landing = (since: string, landedAt = since): Pending => ({
  sha: 'a'.repeat(40),
  branch: 'feat',
  since,
  at: landedAt,
});

test.each<
  [
    string,
    {
      readonly pending?: Pending;
      readonly asked?: string;
      readonly busy?: readonly string[];
      readonly now: string;
    },
    RestartDecision,
  ]
>([
  [
    'nothing landed: nothing to do',
    { now: '2026-12-03T11:00:00Z' },
    { action: 'none' },
  ],
  [
    'landed before this process started: it runs that code already',
    {
      pending: landing('2026-12-03T09:00:00Z', '2026-12-03T09:59:00Z'),
      now: '2026-12-03T10:01:00Z',
    },
    { action: 'done' },
  ],
  [
    'landed, nothing running, the last restart long ago: restart',
    { pending: landing('2026-12-03T10:30:00Z'), now: '2026-12-03T10:31:00Z' },
    { action: 'restart' },
  ],
  [
    'the landing wake is still running: wait for it',
    {
      pending: landing('2026-12-03T10:30:00Z'),
      busy: ['1 wake running'],
      now: '2026-12-03T10:31:00Z',
    },
    { action: 'wait', why: '1 wake running' },
  ],
  [
    'a job and a call: wait for both',
    {
      pending: landing('2026-12-03T10:30:00Z'),
      busy: ['1 wake running (1 job)', '1 call live'],
      now: '2026-12-03T10:40:00Z',
    },
    { action: 'wait', why: '1 wake running (1 job); 1 call live' },
  ],
  [
    'busy past the longest wait since the first landing: restart anyway, saying what it cuts off',
    {
      pending: landing('2026-12-03T10:30:00Z', '2026-12-03T10:50:00Z'),
      busy: ['1 call live'],
      now: '2026-12-03T11:00:00Z',
    },
    { action: 'restart', cutOff: '1 call live' },
  ],
  [
    "a pending this process hadn't cleared yet: the wait counts from this process's start, not from before it",
    {
      pending: landing('2026-12-03T09:30:00Z', '2026-12-03T10:12:00Z'),
      busy: ['1 wake running'],
      now: '2026-12-03T10:20:00Z',
    },
    { action: 'wait', why: '1 wake running' },
  ],
  [
    'this process started under 10m ago: not again yet, even when idle',
    { pending: landing('2026-12-03T10:02:00Z'), now: '2026-12-03T10:05:00Z' },
    { action: 'wait', why: 'the last restart was under 10m ago' },
  ],
  [
    'a restart was asked under 10m ago and never came: not again yet',
    {
      pending: landing('2026-12-03T10:30:00Z'),
      asked: '2026-12-03T10:31:00Z',
      now: '2026-12-03T10:35:00Z',
    },
    { action: 'wait', why: 'the last restart was under 10m ago' },
  ],
  [
    'a restart was asked over 10m ago and never came: ask again',
    {
      pending: landing('2026-12-03T10:30:00Z'),
      asked: '2026-12-03T10:31:00Z',
      now: '2026-12-03T10:41:00Z',
    },
    { action: 'restart' },
  ],
  [
    'a guard outranks the longest wait',
    {
      pending: landing('2026-12-03T10:20:00Z'),
      asked: '2026-12-03T10:55:00Z',
      busy: ['1 wake running'],
      now: '2026-12-03T11:00:00Z',
    },
    { action: 'wait', why: 'the last restart was under 10m ago' },
  ],
])('%s', (_name, { pending, asked, busy, now }, expected) => {
  expect(
    decideRestart(
      {
        pending,
        startedAt: at(started),
        asked: asked === undefined ? undefined : at(asked),
        busy: busy ?? [],
        now: at(now),
      },
      restartLimits
    )
  ).toEqual(expected);
});

test('the running wakes, in words, with the jobs among them named', () => {
  expect(wakesBusy([])).toBeUndefined();
  expect(wakesBusy([{}])).toBe('1 wake running');
  expect(
    wakesBusy([{}, { job: { taskId: 't', label: 'l' } }, { job: {} }])
  ).toBe('3 wakes running (2 jobs)');
});

const file = '/agent/state/run/heartbeat/restart.json';

/** The pass's ports on a memory disk, from a process that started at `started`. */
const setup = (busy: (string | undefined)[] = []) => {
  const clock = fixedClock(started);
  /** Whether the one-minute check is set, and the commits HEAD holds. */
  const check = { armed: false };
  const head = new Set(['a'.repeat(40), 'b'.repeat(40), 'c'.repeat(40)]);
  const disk = memoryDisk(undefined, clock);
  const logged: string[] = [];
  const restarts: string[] = [];
  const locks: string[] = [];
  const ports: PassPorts = {
    locked: async (act) => {
      locks.push('held');
      try {
        return await act();
      } finally {
        locks.push('released');
      }
    },
    read: () => readJson(disk, file, RestartRecord),
    write: (record) => writeJson(disk, file, record),
    now: () => clock.now(),
    arm: async () => {
      check.armed = true;
    },
    disarm: async () => {
      check.armed = false;
    },
    onHead: async (sha) => head.has(sha),
    startedAt: at(started),
    busy: busy.map((line) => async () => line),
    restart: async () => {
      restarts.push(clock.now().toString());
    },
    limits: restartLimits,
    log: async (entry) => {
      logged.push(String(Reflect.get(entry, 'line')));
    },
  };
  const record = () => readJson(disk, file, RestartRecord);
  return {
    clock,
    ports,
    logged,
    restarts,
    locks,
    record,
    check,
    head,
    said: new Map(),
  };
};

const minute = 60_000;

test('a landing leaves a restart pending; the pass restarts onto it once nothing runs, and logs a wait once', async () => {
  const running: (string | undefined)[] = ['1 wake running'];
  const box = setup();
  const ports: PassPorts = {
    ...box.ports,
    busy: [async () => running[0]],
  };
  box.clock.advance(20 * minute);
  await restartPending(ports)({ sha: 'b'.repeat(40), branch: 'feat' });
  expect(await box.record()).toEqual({
    pending: {
      sha: 'b'.repeat(40),
      branch: 'feat',
      since: '2026-12-03T10:20:00Z',
      at: '2026-12-03T10:20:00Z',
    },
  });

  // The landing's own wake is still running: two minutes of waiting, one line.
  expect(await restartPass(ports, box.said)).toMatchObject({ action: 'wait' });
  box.clock.advance(minute);
  expect(await restartPass(ports, box.said)).toMatchObject({ action: 'wait' });
  expect(box.logged).toEqual([
    'restart: onto bbbbbbbbbbbb waits: 1 wake running',
  ]);
  expect(box.restarts).toEqual([]);

  running[0] = undefined;
  box.clock.advance(minute);
  expect(await restartPass(ports, box.said)).toEqual({ action: 'restart' });
  expect(box.restarts).toEqual(['2026-12-03T10:22:00Z']);
  expect(box.logged.at(-1)).toBe('restart: onto bbbbbbbbbbbb, nothing running');
  // Kept until a process started after the landing finds it done.
  expect(await box.record()).toMatchObject({
    pending: { sha: 'b'.repeat(40) },
    asked: '2026-12-03T10:22:00Z',
  });
  expect(box.locks.filter((step) => step === 'held')).toHaveLength(4);
  expect(box.locks.at(-1)).toBe('released');
});

test('a second landing keeps the wait counted from the first', async () => {
  const box = setup();
  box.clock.advance(20 * minute);
  await restartPending(box.ports)({ sha: 'b'.repeat(40), branch: 'one' });
  box.clock.advance(5 * minute);
  await restartPending(box.ports)({ sha: 'c'.repeat(40), branch: 'two' });
  expect((await box.record())?.pending).toEqual({
    sha: 'c'.repeat(40),
    branch: 'two',
    since: '2026-12-03T10:20:00Z',
    at: '2026-12-03T10:25:00Z',
  });
});

test('the next process, started after the landing, clears it without restarting', async () => {
  const box = setup();
  await box.ports.write({
    pending: landing('2026-12-03T09:40:00Z'),
    asked: '2026-12-03T09:41:00Z',
  });
  box.clock.advance(minute);
  expect(await restartPass(box.ports, box.said)).toEqual({ action: 'done' });
  expect(await box.record()).toEqual({ asked: '2026-12-03T09:41:00Z' });
  expect(box.restarts).toEqual([]);
  expect(box.logged).toEqual(['restart: running aaaaaaaaaaaa, which landed']);
  // Then nothing is pending.
  expect(await restartPass(box.ports, box.said)).toEqual({ action: 'none' });
});

test('a wake that never ends holds the restart for 30 minutes, then the restart cuts it off and says so', async () => {
  const box = setup(['1 wake running', undefined]);
  box.clock.advance(20 * minute);
  await restartPending(box.ports)({ sha: 'b'.repeat(40), branch: 'feat' });
  for (let i = 0; i < 29; i += 1) {
    box.clock.advance(minute);
    expect((await restartPass(box.ports, box.said)).action).toBe('wait');
  }
  box.clock.advance(minute);
  expect(await restartPass(box.ports, box.said)).toEqual({
    action: 'restart',
    cutOff: '1 wake running',
  });
  expect(box.logged).toEqual([
    'restart: onto bbbbbbbbbbbb waits: 1 wake running',
    'restart: onto bbbbbbbbbbbb after waiting 30m, cutting off 1 wake running',
  ]);
  expect(box.restarts).toHaveLength(1);
});

test('a reporter that fails reads as busy', async () => {
  const box = setup();
  const ports: PassPorts = {
    ...box.ports,
    busy: [
      async () => {
        throw new Error('no /proc');
      },
    ],
  };
  box.clock.advance(20 * minute);
  await restartPending(ports)({ sha: 'b'.repeat(40), branch: 'feat' });
  expect(await restartPass(ports, box.said)).toEqual({
    action: 'wait',
    why: "couldn't tell what runs: no /proc",
  });
});

test('nothing pending asks no area what runs', async () => {
  const box = setup();
  let asked = 0;
  const ports: PassPorts = {
    ...box.ports,
    busy: [
      async () => {
        asked += 1;
        return 'busy';
      },
    ],
  };
  expect(await restartPass(ports, box.said)).toEqual({ action: 'none' });
  expect(asked).toBe(0);
});

test('the one-minute check is set only while a restart is pending', async () => {
  const box = setup();
  box.clock.advance(20 * minute);
  await restartPending(box.ports)({ sha: 'b'.repeat(40), branch: 'feat' });
  expect(box.check.armed).toBe(true);
  box.clock.advance(minute);
  expect(await restartPass(box.ports, box.said)).toEqual({ action: 'restart' });
  // Still set: the restart may never come, and is asked again after the guard.
  expect(box.check.armed).toBe(true);
  // Nothing pending at all: it removes itself.
  const idle = setup();
  idle.check.armed = true;
  expect(await restartPass(idle.ports, idle.said)).toEqual({ action: 'none' });
  expect(idle.check.armed).toBe(false);
});

test('a boot sets the check again only when a restart is still pending', async () => {
  const box = setup();
  expect(await armIfPending(box.ports)).toBe(false);
  expect(box.check.armed).toBe(false);
  await box.ports.write({ pending: landing('2026-12-03T10:30:00Z') });
  expect(await armIfPending(box.ports)).toBe(true);
  expect(box.check.armed).toBe(true);
});

test('a boot that rolled the landing back says so, and clears it all the same', async () => {
  const box = setup();
  box.head.delete('a'.repeat(40));
  box.check.armed = true;
  await box.ports.write({ pending: landing('2026-12-03T09:40:00Z') });
  expect(await restartPass(box.ports, box.said)).toEqual({ action: 'done' });
  expect(box.logged).toEqual([
    "restart: aaaaaaaaaaaa landed, but this boot doesn't hold it: rolled back after failed boots",
  ]);
  expect(box.check.armed).toBe(false);
  expect((await box.record())?.pending).toBeUndefined();
});
