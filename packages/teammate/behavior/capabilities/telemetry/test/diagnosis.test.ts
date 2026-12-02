import { expect, test } from 'bun:test';
import type { Agent, WakeContext, Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { channel } from '@macro-inc/muppet/core/event';
import { parallel } from '@macro-inc/muppet/runtimes/parallel';
import {
  type SpanRecord,
  spanRing,
} from '@macro-inc/muppet/utilities/telemetry';
import { passthrough, type Trace } from '../../../agent/trace.ts';
import { wakeSpan } from '../../../agent/wake.ts';
import { wakes as wakeRegistry } from '../../../agent/wakes.ts';
import { watchedRing } from '../../../context/telemetry.ts';
import { join, memoryDisk } from '../../../context/test/fakes.ts';
import { diagnosisHandlers } from '../../../events/handlers/diagnose.ts';
import {
  decide,
  diagnosisLimits,
  diagnosisRequest,
  recovers,
  withinLimits,
} from '../diagnosis.ts';
import {
  type CapabilityFailed,
  type FailureLine,
  ourMessage,
  scriptName,
  scriptSpan,
  telemetryRecords,
} from '../failures.ts';

const start = Temporal.Instant.from('2026-12-01T14:00:00Z');
const dayBegan = Temporal.Instant.from('2026-12-01T05:00:00Z');

const failure = (extra: Partial<CapabilityFailed> = {}): CapabilityFailed => ({
  kind: 'script',
  name: scriptName,
  version: 'own',
  step: 'threw',
  errorClass: 'threw',
  ourMessage: ourMessage('script', 'threw'),
  traceId: 'trace-1',
  at: start.toString(),
  ...extra,
});

const diagnosed = (
  at: Temporal.Instant,
  extra: Partial<FailureLine> = {}
): FailureLine => ({
  ...failure(),
  at: at.toString(),
  wake: 'diagnosed',
  ...extra,
});

const decision = (lines: readonly FailureLine[], spent = 0) =>
  decide({
    failed: failure(),
    lines,
    now: start,
    dayBegan,
    spent,
    perDayUsd: 50,
  });

test('a failure of the same kind and class is diagnosed at most once an hour', () => {
  expect(decision([diagnosed(start.subtract({ minutes: 30 }))])).toEqual({
    kind: 'skip',
    why: 'recent',
  });
  expect(decision([diagnosed(start.subtract({ minutes: 61 }))])).toEqual({
    kind: 'go',
  });
  // Another class of failure is another failure.
  expect(
    decision([
      diagnosed(start.subtract({ minutes: 5 }), { errorClass: 'timed_out' }),
    ])
  ).toEqual({ kind: 'go' });
});

test('at most six a day, and none once most of the day is spent', () => {
  const six = Array.from({ length: diagnosisLimits.perDay }, (_, i) =>
    diagnosed(dayBegan.add({ minutes: i }), { errorClass: 'no_main' })
  );
  expect(decision(six)).toEqual({ kind: 'skip', why: 'daily' });
  // Yesterday's don't count.
  expect(
    decision(
      six.map((line) => ({
        ...line,
        at: dayBegan.subtract({ hours: 1 }).toString(),
      }))
    )
  ).toEqual({ kind: 'go' });
  expect(decision([], 40)).toEqual({ kind: 'skip', why: 'budget' });
  expect(decision([], 39.99)).toEqual({ kind: 'go' });
});

const scriptRun = (
  wakeId: string,
  at: Temporal.Instant,
  status: SpanRecord['status']
): SpanRecord => ({
  traceId: 'trace-1',
  spanId: `s-${at.toString()}`,
  name: scriptSpan,
  start: at.toString(),
  durationMs: 5,
  status,
  attributes: { 'agent.wake_id': wakeId },
});

const wakeEnd = (wakeId: string, at: Temporal.Instant): SpanRecord => ({
  ...scriptRun(wakeId, at, 'unset'),
  spanId: `wake-${wakeId}`,
  name: wakeSpan,
});

test('the one guard: once per kind in its window, a daily count, and the budget', () => {
  const limits = {
    sameEvery: Temporal.Duration.from({ hours: 1 }),
    perDay: 2,
    spentShare: 0.8,
  };
  const facts = {
    limits,
    same: [],
    all: [],
    now: start,
    dayBegan: start.subtract({ hours: 5 }),
    spent: 0,
    perDayUsd: 10,
  };
  expect(withinLimits(facts)).toEqual({ kind: 'go' });
  expect(
    withinLimits({ ...facts, same: [start.subtract({ minutes: 30 })] })
  ).toEqual({ kind: 'skip', why: 'recent' });
  expect(
    withinLimits({ ...facts, same: [start.subtract({ minutes: 90 })] })
  ).toEqual({ kind: 'go' });
  expect(
    withinLimits({
      ...facts,
      all: [start.subtract({ hours: 2 }), start.subtract({ hours: 3 })],
    })
  ).toEqual({ kind: 'skip', why: 'daily' });
  // Yesterday's don't count.
  expect(
    withinLimits({
      ...facts,
      all: [start.subtract({ hours: 6 }), start.subtract({ hours: 7 })],
    })
  ).toEqual({ kind: 'go' });
  expect(withinLimits({ ...facts, spent: 8 })).toEqual({
    kind: 'skip',
    why: 'budget',
  });
});

test('a script that worked in the same wake, after the failure, recovers it', () => {
  const failed = failure({ wakeId: 'w1' });
  const after = start.add({ seconds: 5 });
  const before = start.subtract({ seconds: 5 });
  expect(recovers(scriptRun('w1', after, 'unset'), failed)).toBe(true);
  expect(recovers(scriptRun('w1', before, 'unset'), failed)).toBe(false);
  expect(recovers(scriptRun('w2', after, 'unset'), failed)).toBe(false);
  expect(recovers(scriptRun('w1', after, 'error'), failed)).toBe(false);
  expect(recovers(scriptRun('w1', after, 'unset'), failure())).toBe(false);
});

test("the request is our words and the failure's fields", () => {
  expect(diagnosisRequest(failure())).toStartWith(
    "Something you ran failed: the script threw while it ran. What failed: script `RunCapabilityScript` (own), at `threw`. Its trace is trace-1: read it with telemetry's `recent({ traceId })`."
  );
  expect(diagnosisRequest(failure({ traceId: undefined }))).toContain(
    'It has no trace.'
  );
});

/** Lets everything already resolved run, without any time passing. */
const settle = async (): Promise<void> => {
  for (let turn = 0; turn < 50; turn += 1)
    await new Promise<void>((resolve) => setImmediate(resolve));
};

const harness = ({
  spent = 0,
  trace = passthrough,
}: {
  readonly spent?: number;
  readonly trace?: Trace;
} = {}) => {
  let now = start;
  const disk = memoryDisk();
  // A ring that keeps a minute only: a long wake outlives what it holds.
  const ring = watchedRing(
    spanRing({
      clock: { now: () => now },
      window: Temporal.Duration.from({ minutes: 1 }),
    }),
    () => undefined
  );
  const failures = channel<CapabilityFailed>();
  const records = telemetryRecords({ disk, join, directory: '/t' });
  const wakes = wakeRegistry();
  const requests: string[] = [];
  /** Each wake as it runs: end it to finish the wake. */
  const running: {
    readonly wake: WakeContext;
    readonly end: (woke: Woke) => void;
  }[] = [];
  /** The pending sleeps: the longest wait, which a test may let run out. */
  const sleeps: (() => void)[] = [];
  let ids = 0;
  const agent: Agent = {
    wake: (wake) =>
      new Promise<Woke>((end) => {
        ids += 1;
        wakes.started(wake.event, `diagnosis-${ids}`);
        requests.push(wake.request);
        running.push({ wake, end });
      }),
  };
  const runtime = behavior()
    .decorate({
      ring,
      telemetryRecords: records,
      wakes,
      agent,
      trace,
      log: { event: async () => undefined },
      clock: {
        now: () => now,
        sleep: () =>
          new Promise<void>((resolve) => {
            sleeps.push(resolve);
          }),
      },
      budgetToday: async () => ({ spent, perDayUsd: 50, began: dayBegan }),
    })
    .use(
      diagnosisHandlers({ sources: { capabilityFailures: failures.source } })
    )
    .on(
      (sources) => sources.hooks.failed,
      async () => undefined
    )
    .run(
      parallel({
        systemPrompt: '',
        load: async () => {
          throw new Error('no script is run');
        },
        signatures: async () => '',
        script: { file: '/agent/script.ts', name: 'Script' },
      })
    );
  // The runtime runs for the whole test: a rejection of it surfaces here.
  const settled = () => Promise.race([runtime, settle()]);
  const fail = async (failed: CapabilityFailed) => {
    await settled();
    await failures.push(failed);
    await settled();
  };
  const outcomes = async () =>
    (await records.lines()).map((line) => line.why ?? line.wake);
  return {
    ring,
    requests,
    running,
    sleeps,
    fail,
    outcomes,
    records,
    pass: (duration: Temporal.DurationLike) => {
      now = now.add(duration);
    },
  };
};

test('a failure outside any wake is diagnosed at once, with our request', async () => {
  const { requests, fail, outcomes } = harness();
  await fail(failure());
  expect(requests).toEqual([diagnosisRequest(failure())]);
  expect(await outcomes()).toEqual(['diagnosed']);
});

test('the decision starts under the span that failed, and the diagnosis wake under the decision', async () => {
  const spans: { readonly name: string; readonly parent?: string }[] = [];
  const trace: Trace = (name, run, parent) => {
    spans.push({ name, ...(parent === undefined ? {} : { parent }) });
    return run({
      set: () => undefined,
      traceparent: () => `00-${'a'.repeat(32)}-${'b'.repeat(16)}-01`,
    });
  };
  const { fail, outcomes } = harness({ trace });
  await fail(failure({ traceId: 'c'.repeat(32), spanId: 'd'.repeat(16) }));
  expect(await outcomes()).toEqual(['diagnosed']);
  expect(spans).toEqual([
    {
      name: 'agent.diagnosis',
      parent: `00-${'c'.repeat(32)}-${'d'.repeat(16)}-01`,
    },
    {
      name: 'agent.diagnosis.wake',
      parent: `00-${'a'.repeat(32)}-${'b'.repeat(16)}-01`,
    },
  ]);
});

test('a wake that recovered early is not diagnosed, however long it ran after', async () => {
  const { ring, requests, fail, outcomes, pass } = harness();
  await fail(failure({ wakeId: 'w1' }));
  pass({ seconds: 5 });
  ring.record(scriptRun('w1', start.add({ seconds: 5 }), 'unset'));
  // The wake runs on long after: the ring lets the recovery go.
  pass({ minutes: 40 });
  ring.record(wakeEnd('w1', start.add({ minutes: 40 })));
  await settle();
  expect(ring.recent({ name: scriptSpan })).toEqual([]);
  expect(requests).toEqual([]);
  expect(await outcomes()).toEqual(['recovered']);
});

test("a wake that didn't recover is diagnosed once it ends, dated then", async () => {
  const { ring, requests, fail, records, pass } = harness();
  await fail(failure({ wakeId: 'w1' }));
  expect(requests).toEqual([]);
  pass({ minutes: 90 });
  ring.record(wakeEnd('w1', start.add({ minutes: 90 })));
  await settle();
  expect(requests).toHaveLength(1);
  // The diagnosis counts from when it was decided, not when the failure was.
  expect((await records.lines()).map((line) => line.at)).toEqual([
    start.add({ minutes: 90 }).toString(),
  ]);
});

test('two failures of one class in one wake are diagnosed once', async () => {
  const { ring, requests, fail, outcomes } = harness();
  await fail(failure({ wakeId: 'w1' }));
  await fail(
    failure({ wakeId: 'w1', at: start.add({ seconds: 1 }).toString() })
  );
  ring.record(wakeEnd('w1', start.add({ seconds: 9 })));
  await settle();
  expect(requests).toHaveLength(1);
  expect((await outcomes()).sort()).toEqual(['diagnosed', 'recent']);
});

test('a wake that never says it ended is diagnosed once no wake could still run', async () => {
  const { requests, sleeps, fail } = harness();
  await fail(failure({ wakeId: 'w1' }));
  expect(requests).toEqual([]);
  for (const resolve of sleeps) resolve();
  await settle();
  expect(requests).toHaveLength(1);
});

test("a diagnosis's own failure never wakes another", async () => {
  const { requests, running, fail, outcomes } = harness();
  await fail(failure());
  expect(requests).toHaveLength(1);
  // The diagnosis's script fails, inside the diagnosis's wake.
  await fail(failure({ wakeId: 'diagnosis-1', errorClass: 'timed_out' }));
  expect(requests).toHaveLength(1);
  expect(await outcomes()).toEqual(['diagnosed', 'diagnosis']);
  running[0]?.end({ kind: 'done', reply: '' });
});

test('a day mostly spent diagnoses nothing', async () => {
  const { requests, fail, outcomes } = harness({ spent: 45 });
  await fail(failure());
  expect(requests).toEqual([]);
  expect(await outcomes()).toEqual(['budget']);
});
