import { expect, test } from 'bun:test';
import type { Trace } from '../../../agent/trace.ts';
import { myUsage } from '../index.ts';
import {
  type DayRuns,
  meteredCache,
  meteredOf,
  periodStarts,
  type UsagePorts,
  usage,
} from '../usage.ts';

const now = Temporal.Instant.from('2026-12-04T15:00:00Z');
const since = periodStarts(now, 'America/New_York');

/** The ledger's last 30 owner days, today first: three days with runs. */
const ledger: readonly DayRuns[] = Array.from({ length: 30 }, (_, before) => ({
  day: Temporal.PlainDate.from('2026-12-04')
    .subtract({ days: before })
    .toString(),
  runs:
    before === 0
      ? [
          { event: 'conversations', costUsd: 0.5 },
          { event: 'conversations', costUsd: 0.25 },
          { event: 'later', costUsd: 1 },
        ]
      : before === 3
        ? [{ event: 'later', costUsd: 2 }]
        : before === 20
          ? [{ event: 'mail', costUsd: 4 }]
          : [],
}));

/** Every part answering, as on a teammate a month in. */
const everything: UsagePorts = {
  metered: async () => ({
    todayUsd: 1.9,
    last7DaysUsd: 4.1,
    last30DaysUsd: 8.333,
    countedLast30DaysUsd: 0,
  }),
  meteredGlance: () => undefined,
  runs: async (days) => ledger.slice(0, days),
  jobs: async () => [
    { status: 'queued', outcome: undefined, endedAt: undefined },
    { status: 'paused', outcome: 'paused', endedAt: '2026-12-04T14:00:00Z' },
    { status: 'done', outcome: 'done', endedAt: '2026-12-04T13:00:00Z' },
    { status: 'done', outcome: 'done', endedAt: '2026-12-01T13:00:00Z' },
    { status: 'failed', outcome: 'timed_out', endedAt: '2026-11-20T13:00:00Z' },
    { status: 'done', outcome: 'done', endedAt: '2026-10-01T13:00:00Z' },
  ],
  pausedForCredits: async () => false,
};

const budget = { perRunUsd: 5, perDayUsd: 50 };

test('usage tells spend by period from the meter and the ledger, by kind of wake, with budget, credits and jobs', async () => {
  expect(await usage(everything, { budget, since })).toEqual({
    metered: {
      todayUsd: 1.9,
      last7DaysUsd: 4.1,
      last30DaysUsd: 8.33,
      countedLast30DaysUsd: 0,
    },
    runs: {
      today: {
        wakes: 3,
        spentUsd: 1.75,
        byKind: {
          conversations: { wakes: 2, spentUsd: 0.75 },
          later: { wakes: 1, spentUsd: 1 },
        },
      },
      last7Days: {
        wakes: 4,
        spentUsd: 3.75,
        byKind: {
          conversations: { wakes: 2, spentUsd: 0.75 },
          later: { wakes: 2, spentUsd: 3 },
        },
      },
      last30Days: {
        wakes: 5,
        spentUsd: 7.75,
        byKind: {
          conversations: { wakes: 2, spentUsd: 0.75 },
          later: { wakes: 2, spentUsd: 3 },
          mail: { wakes: 1, spentUsd: 4 },
        },
      },
    },
    budget: { perRunUsd: 5, perDayUsd: 50, leftTodayUsd: 48.25 },
    credits: { pausedForCredits: false },
    jobs: {
      open: { queued: 1, running: 0, blocked: 0, paused: 1 },
      ended: {
        today: { done: 1, failed: 0, cancelled: 0 },
        last7Days: { done: 2, failed: 0, cancelled: 0 },
        last30Days: { done: 2, failed: 1, cancelled: 0 },
      },
    },
    unavailable: [],
  });
});

test("a meter that can't be read is left out and says why; the rest is still told", async () => {
  const answered = await usage(
    {
      ...everything,
      metered: async () => {
        throw new Error('auth service unavailable at https://auth.example');
      },
      jobs: () => new Promise(() => undefined),
    },
    { budget, since },
    50
  );
  expect(answered.metered).toBeUndefined();
  expect(answered.jobs).toBeUndefined();
  expect(answered.runs?.today.wakes).toBe(3);
  expect(answered.unavailable).toEqual([
    {
      part: "Macro's meter",
      why: 'auth service unavailable at <address>',
    },
    { part: 'jobs', why: "didn't answer in time" },
  ]);
});

test("the owner's periods start at their midnight", () => {
  expect(since.today.toString()).toBe('2026-12-04T05:00:00Z');
  expect(since.last7Days.toString()).toBe('2026-11-28T05:00:00Z');
  expect(since.last30Days.toString()).toBe('2026-11-05T05:00:00Z');
});

test("the meter's cents are dollars", () => {
  expect(
    meteredOf({
      today: { modelCostCents: 190 },
      last7Days: { modelCostCents: 410 },
      last30Days: { modelCostCents: 833, countedCostCents: 12 },
    })
  ).toEqual({
    todayUsd: 1.9,
    last7DaysUsd: 4.1,
    last30DaysUsd: 8.33,
    countedLast30DaysUsd: 0.12,
  });
});

test('a glance never waits: it starts a read when there is none or it is stale, and gives the last answer', async () => {
  let clock = 0;
  let reads = 0;
  let answer: (() => void) | undefined;
  const cache = meteredCache({
    read: () =>
      new Promise((resolve) => {
        reads += 1;
        answer = () =>
          resolve({
            todayUsd: reads,
            last7DaysUsd: reads,
            last30DaysUsd: reads,
            countedLast30DaysUsd: 0,
          });
      }),
    now: () => clock,
    ttlMs: 1_000,
  });

  expect(cache.meteredGlance()).toBeUndefined();
  expect(cache.meteredGlance()).toBeUndefined();
  expect(reads).toBe(1);
  answer?.();
  await cache.metered();
  expect(cache.meteredGlance()?.last30DaysUsd).toBe(1);
  expect(reads).toBe(1);

  clock = 1_001;
  expect(cache.meteredGlance()?.last30DaysUsd).toBe(1);
  expect(reads).toBe(2);
  answer?.();
  await cache.metered();
  expect(cache.meteredGlance()?.last30DaysUsd).toBe(2);
});

test('myUsage records counts on its span, never amounts', async () => {
  const spans: { name: string; fields: Record<string, unknown> }[] = [];
  const trace: Trace = async (name, run) => {
    const fields: Record<string, unknown> = {};
    spans.push({ name, fields });
    return run({
      set: (key, value) => {
        fields[key] = value;
      },
      traceparent: () => undefined,
    });
  };

  const answered = await myUsage({
    usage: everything,
    config: { budget, timeZone: 'America/New_York' },
    trace,
    clock: { now: () => now },
  });

  expect(answered.runs?.last30Days.wakes).toBe(5);
  expect(spans).toEqual([
    {
      name: 'agent.about.usage',
      fields: {
        'usage.unavailable': 0,
        'usage.metered': true,
        'usage.wakes_30_days': 5,
        'usage.kinds_30_days': 3,
        'usage.jobs_done_30_days': 2,
      },
    },
  ]);
});
