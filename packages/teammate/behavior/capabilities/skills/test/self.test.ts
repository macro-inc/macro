import { expect, test } from 'bun:test';
import {
  gapOf,
  type Proposal,
  refusal,
  retimed,
  type ScheduleView,
  type SelfChange,
  tallied,
} from '../self.ts';

const now = Temporal.Instant.from('2026-12-04T12:00:00Z');
const schedules: readonly ScheduleView[] = [
  {
    name: 'tick',
    when: 'every hour at minute 1 and 31',
    schedule: { rule: 'FREQ=HOURLY;BYMINUTE=1,31' },
    paused: false,
  },
  {
    name: 'digest',
    when: 'every day at 09:00',
    schedule: {
      rule: 'FREQ=DAILY;BYHOUR=9;BYMINUTE=0',
      data: { wake: 'digest' },
    },
    paused: false,
  },
];
const proposal = (name: string, timing: Proposal['timing']): Proposal => ({
  kind: 'schedule',
  name,
  timing,
  why: 'test',
  cause: 'wake w1',
});
const change = (
  target: string,
  at: string,
  outcome: SelfChange['outcome'] = 'applied'
): SelfChange => ({
  id: `${target}-${at}`,
  at,
  kind: 'schedule',
  target,
  why: 'test',
  cause: 'wake w0',
  outcome,
});
const state = (changes: readonly SelfChange[] = []) => ({
  schedules,
  changes,
  now,
});

test('a timing is spaced by its shortest gap', () => {
  expect(gapOf({ every: '45m' }, now)).toBe(45 * 60_000);
  expect(gapOf({ rule: 'FREQ=HOURLY;BYMINUTE=1,31' }, now)).toBe(30 * 60_000);
});

test('the heartbeat stays between every 15 minutes and every 4 hours, and others no more often than every 15 minutes', () => {
  expect(refusal(proposal('tick', { every: '45m' }), state())).toBeUndefined();
  expect(refusal(proposal('tick', { every: '5m' }), state())).toBe(
    'it would fire every 5 min; at most every 15 min'
  );
  expect(refusal(proposal('tick', { every: '6h' }), state())).toBe(
    'it would fire only every 6 h; at least every 4 h'
  );
  expect(refusal(proposal('digest', { every: '10m' }), state())).toBe(
    'it would fire every 10 min; at most every 15 min'
  );
  expect(
    refusal(
      proposal('digest', { rule: 'FREQ=WEEKLY;BYDAY=MO;BYHOUR=9' }),
      state()
    )
  ).toBeUndefined();
  expect(refusal(proposal('nope', { every: '1h' }), state())).toBe(
    'no schedule "nope"'
  );
  expect(
    refusal(proposal('digest', { rule: 'NOT A RULE' }), state())
  ).toBeDefined();
});

test('one change per schedule a day, three a week, and none for a week after an owner revert', () => {
  expect(
    refusal(
      proposal('tick', { every: '1h' }),
      state([change('tick', '2026-12-04T08:00:00Z')])
    )
  ).toBe('"tick" already changed today');
  expect(
    refusal(
      proposal('tick', { every: '1h' }),
      state([change('tick', '2026-12-03T08:00:00Z')])
    )
  ).toBeUndefined();
  expect(
    refusal(
      proposal('tick', { every: '1h' }),
      state([
        change('digest', '2026-11-30T08:00:00Z'),
        change('digest', '2026-12-01T08:00:00Z'),
        change('digest', '2026-12-02T08:00:00Z'),
      ])
    )
  ).toBe('3 changes this week already');
  expect(
    refusal(
      proposal('digest', { every: '1h' }),
      state([change('digest', '2026-11-30T08:00:00Z', 'reverted')])
    )
  ).toContain('frozen for 7 days');
  expect(
    refusal(
      proposal('tick', { every: '1h' }),
      state([change('tick', '2026-12-04T08:00:00Z', 'refused')])
    )
  ).toBeUndefined();
});

test('a retimed schedule keeps what it does and why it exists', () => {
  expect(
    retimed(
      {
        rule: 'FREQ=DAILY;BYHOUR=9',
        data: { wake: 'digest' },
        why: 'w',
        catchUp: true,
      },
      { every: '2h' }
    )
  ).toEqual({
    every: '2h',
    data: { wake: 'digest' },
    why: 'w',
  });
  expect(
    retimed(
      { every: '1h', why: 'w' },
      { rule: 'FREQ=DAILY;BYHOUR=10', tz: 'Europe/Berlin' }
    )
  ).toEqual({
    rule: 'FREQ=DAILY;BYHOUR=10',
    tz: 'Europe/Berlin',
    why: 'w',
  });
});

test('skill runs are tallied by skill and version from the work log', () => {
  expect(
    tallied([
      { skill: 'macro/log-in', version: 1, outcome: 'ok' },
      { skill: 'macro/log-in', version: 1, outcome: 'failed' },
      { skill: 'macro/log-in', version: 2, outcome: 'blocked' },
      { line: 'not a run' },
    ])
  ).toEqual([
    {
      skill: 'macro/log-in',
      version: 1,
      ok: 1,
      blocked: 0,
      needsOwner: 0,
      failed: 1,
    },
    {
      skill: 'macro/log-in',
      version: 2,
      ok: 0,
      blocked: 1,
      needsOwner: 0,
      failed: 0,
    },
  ]);
});
