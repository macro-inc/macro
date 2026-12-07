import { describe, expect, test } from 'bun:test';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import type { Change } from '../../heartbeat/committer.ts';
import { created } from '../digest.ts';
import { jobStore } from '../store.ts';
import {
  dayOf,
  type Ended,
  kindOf,
  WakeLine,
  wakeLine,
  wakes,
  withRun,
} from '../wakes.ts';

const ended = (overrides: Partial<Ended> = {}): Ended => ({
  wakeId: 'w1',
  event: 'conversations',
  session: {
    kind: 'wake',
    id: 's1',
    path: 'state/private/sessions/wake/2026-12/s1.jsonl',
  },
  outcome: 'done',
  costUsd: 0.12,
  turns: 3,
  startedAt: '2026-12-01T23:59:00Z',
  endedAt: '2026-12-02T00:00:30Z',
  ...overrides,
});

describe('a wake line', () => {
  test('names the kind of wake from its event and session', () => {
    expect(kindOf(ended())).toBe('chat');
    expect(kindOf(ended({ event: 'unanswered' }))).toBe('chat');
    expect(kindOf(ended({ event: 'schedules' }))).toBe('schedule');
    expect(kindOf(ended({ event: 'calls' }))).toBe('call');
    expect(kindOf(ended({ event: 'schedules', jobId: 'j1' }))).toBe('job');
    expect(kindOf(ended({ event: 'started' }))).toBe('other');
    expect(kindOf(ended({ event: 'stuckChecks' }))).toBe('heartbeat');
  });
  test('is a valid line, in the UTC day it ended', () => {
    const line = wakeLine(ended({ costUsd: -1, reason: 'no_reply' }));
    expect(WakeLine.parse(line)).toEqual(line);
    expect(line.costUsd).toBe(0);
    expect(line.sessionPath).toBe(
      'state/private/sessions/wake/2026-12/s1.jsonl'
    );
    expect(dayOf(line.endedAt)).toBe('2026-12-02');
  });
  test("a job's run adds its cost and session to the job", () => {
    const digest = created({
      id: 'j1',
      label: 'l',
      request: 'r',
      now: Temporal.Instant.from('2026-12-01T00:00:00Z'),
    });
    const once = withRun(digest, ended({ jobId: 'j1', costUsd: 0.5 }));
    const twice = withRun(once, ended({ jobId: 'j1', costUsd: 0.25 }));
    expect(twice.costUsd).toBe(0.75);
    expect(twice.sessionPath).toBe(
      'state/private/sessions/wake/2026-12/s1.jsonl'
    );
  });
});

describe('wakes.ended', () => {
  test("appends the day's file, folds a job's run into its digest, and asks for a commit", async () => {
    const disk = memoryDisk();
    const freeLock = async () => ({ release: () => {} });
    const jobs = jobStore({
      disk,
      join,
      directory: '.jobs',
      locks: 'run/jobs',
      lock: freeLock,
    });
    const clock = fixedClock('2026-12-01T00:00:00Z');
    await jobs.change('j1', () =>
      created({ id: 'j1', label: 'sign up', request: 'r', now: clock.now() })
    );
    const asked: Change[] = [];
    const log = wakes({
      disk,
      join,
      directory: 'state/jobs/wakes',
      jobs,
      commits: { soon: (change) => void asked.push(change) },
    });
    await log.ended(ended());
    await log.ended(ended({ wakeId: 'w2', jobId: 'j1', costUsd: 0.4 }));
    const lines = (disk.files.get('state/jobs/wakes/2026-12-02.jsonl') ?? '')
      .trim()
      .split('\n')
      .map((line) => WakeLine.parse(JSON.parse(line)));
    expect(lines.map(({ wakeId, kind }) => [wakeId, kind])).toEqual([
      ['w1', 'chat'],
      ['w2', 'job'],
    ]);
    expect((await jobs.read('j1'))?.costUsd).toBe(0.4);
    expect(asked).toEqual([
      { what: 'wake', urgent: false },
      { what: 'run ended', job: 'sign up', urgent: false },
    ]);
  });
});
