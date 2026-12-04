import { describe, expect, test } from 'bun:test';
import type { Files } from '../../../core/state.ts';
import type { Clock } from '../../time/index.ts';
import {
  aliveEveryMs,
  type BootRecord,
  boot,
  reasonOf,
  type Started,
  startedOf,
  type Versions,
} from '../index.ts';

const memoryFiles = (): Files & { readonly all: Map<string, string> } => {
  const all = new Map<string, string>();
  return {
    all,
    read: async (path) => all.get(path),
    write: async (path, text) => {
      all.set(path, text);
    },
  };
};

/** A clock whose sleep moves time forward, and can stop the loop after `limit` sleeps. */
const fakeClock = (start: string, onSleep: () => void = () => {}): Clock => {
  let now = Temporal.Instant.from(start);
  return {
    now: () => now,
    sleep: async (ms) => {
      now = now.add({ milliseconds: ms });
      onSleep();
    },
  };
};

const v1: Versions = { runtime: '1.0.0', package: '0.3.0', host: 'a' };
const record = 'run/boot/record.json';
const cleanStop = 'run/boot/clean-stop.json';

const previous = (overrides: Partial<BootRecord> = {}): BootRecord => ({
  bootId: 'boot-1',
  startedAt: '2026-12-01T10:00:00Z',
  versions: v1,
  lastAliveAt: '2026-12-01T11:00:00Z',
  ...overrides,
});

const first = async (source: AsyncIterable<Started>): Promise<Started> => {
  for await (const started of source) return started;
  throw new Error('started never fired');
};

describe('reasonOf', () => {
  test('a first boot has no record', () => {
    expect(reasonOf(undefined, false, v1)).toBe('first_boot');
  });
  test('a version change is an update, however the last boot stopped', () => {
    expect(reasonOf(previous(), true, { ...v1, runtime: '1.1.0' })).toBe(
      'update'
    );
    expect(reasonOf(previous(), false, { ...v1, package: '0.4.0' })).toBe(
      'update'
    );
  });
  test('another host is a move', () => {
    expect(reasonOf(previous(), true, { ...v1, host: 'b' })).toBe('host_move');
  });
  test('an unknown host is not a move', () => {
    expect(
      reasonOf(previous(), true, { runtime: '1.0.0', package: '0.3.0' })
    ).toBe('restart');
  });
  test('a clean stop is a restart, anything else a crash', () => {
    expect(reasonOf(previous(), true, v1)).toBe('restart');
    expect(reasonOf(previous(), false, v1)).toBe('crash');
  });
});

describe('startedOf', () => {
  const now = Temporal.Instant.from('2026-12-01T12:00:00Z');
  test('a clean stop counts downtime from the stop', () => {
    const started = startedOf({
      previous: previous(),
      cleanStop: { bootId: 'boot-1', stoppedAt: '2026-12-01T11:59:00Z' },
      bootId: 'boot-2',
      now,
      versions: v1,
    });
    expect(started.reason).toBe('restart');
    expect(started.downMs).toBe(60_000);
    expect(started.previous).toEqual({
      bootId: 'boot-1',
      startedAt: '2026-12-01T10:00:00Z',
      stoppedAt: '2026-12-01T11:59:00Z',
      clean: true,
      versions: v1,
    });
  });
  test("a clean stop of an older boot doesn't make a crash clean", () => {
    const started = startedOf({
      previous: previous(),
      cleanStop: { bootId: 'boot-0', stoppedAt: '2026-12-01T09:00:00Z' },
      bootId: 'boot-2',
      now,
      versions: v1,
    });
    expect(started.reason).toBe('crash');
    expect(started.previous?.clean).toBe(false);
    // From when it was last known alive.
    expect(started.downMs).toBe(60 * 60_000);
  });
  test('a first boot has no previous and no downtime', () => {
    const started = startedOf({
      previous: undefined,
      cleanStop: undefined,
      bootId: 'boot-1',
      now,
      versions: v1,
    });
    expect(started).toEqual({
      bootId: 'boot-1',
      reason: 'first_boot',
      startedAt: '2026-12-01T12:00:00Z',
      versions: v1,
    });
  });
});

describe('boot', () => {
  test('fires started once, writes its record, and a clean stop makes the next boot a restart', async () => {
    const files = memoryFiles();
    const clock = fakeClock('2026-12-01T12:00:00Z');
    const ids = ['boot-a', 'boot-b'];
    const make = () =>
      boot({
        files,
        record,
        cleanStop,
        clock,
        versions: v1,
        id: () => ids.shift() ?? 'none',
        signal: AbortSignal.abort(),
      });

    const one = make();
    expect(one.decorations.boot.bootId).toBe('boot-a');
    const firstStart = await first(one.sources.started);
    expect(firstStart.reason).toBe('first_boot');
    expect(firstStart.bootId).toBe('boot-a');
    expect(JSON.parse(files.all.get(record) ?? '{}').bootId).toBe('boot-a');
    await one.decorations.boot.stopping();

    const two = make();
    const second = await first(two.sources.started);
    expect(second.reason).toBe('restart');
    expect(second.previous?.bootId).toBe('boot-a');
    expect(second.bootId).toBe('boot-b');
  });

  test('without a clean stop the next boot is a crash', async () => {
    const files = memoryFiles();
    const clock = fakeClock('2026-12-01T12:00:00Z');
    const ids = ['boot-a', 'boot-b'];
    const make = () =>
      boot({
        files,
        record,
        cleanStop,
        clock,
        versions: v1,
        id: () => ids.shift() ?? 'none',
        signal: AbortSignal.abort(),
      });
    await first(make().sources.started);
    const second = await first(make().sources.started);
    expect(second.reason).toBe('crash');
  });

  test('started is replayable, so handling it keeps live updates possible', () => {
    const built = boot({
      files: memoryFiles(),
      record,
      cleanStop,
      clock: fakeClock('2026-12-01T12:00:00Z'),
      versions: v1,
      id: () => 'boot-a',
      signal: AbortSignal.abort(),
    });
    expect(built.sources.started.delivery).toBe('replayable');
  });

  test('a torn record reads as a first boot, never a failure', async () => {
    const files = memoryFiles();
    await files.write(record, '{"bootId": ');
    const started = await first(
      boot({
        files,
        record,
        cleanStop,
        clock: fakeClock('2026-12-01T12:00:00Z'),
        versions: v1,
        id: () => 'boot-a',
        signal: AbortSignal.abort(),
      }).sources.started
    );
    expect(started.reason).toBe('first_boot');
  });

  test('keeps the record alive after started, until stopped', async () => {
    const files = memoryFiles();
    const stop = new AbortController();
    let sleeps = 0;
    const clock = fakeClock('2026-12-01T12:00:00Z', () => {
      sleeps += 1;
      if (sleeps === 2) stop.abort();
    });
    const built = boot({
      files,
      record,
      cleanStop,
      clock,
      versions: v1,
      id: () => 'boot-a',
      signal: stop.signal,
    });
    const seen: Started[] = [];
    for await (const started of built.sources.started) seen.push(started);
    expect(seen).toHaveLength(1);
    const kept = JSON.parse(files.all.get(record) ?? '{}');
    // One refresh went through before the stop.
    expect(kept.lastAliveAt).toBe(
      Temporal.Instant.from('2026-12-01T12:00:00Z')
        .add({ milliseconds: aliveEveryMs })
        .toString()
    );
  });
});
