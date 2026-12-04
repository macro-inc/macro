import { expect, test } from 'bun:test';
import type { SpanRecord } from '@macro-inc/muppet/utilities/telemetry';
import { join, memoryDisk } from '../../../context/test/fakes.ts';
import {
  errorClasses,
  failedKinds,
  failedTraceparent,
  failureOf,
  ourMessage,
  runFailure,
  scriptFailure,
  scriptSpan,
  telemetryRecords,
} from '../failures.ts';

const failedScript: SpanRecord = {
  traceId: '4bf92f3577b34da6a3ce929d0e0e4736',
  spanId: 's1',
  name: scriptSpan,
  start: '2026-12-01T14:03:22.118Z',
  durationMs: 800,
  status: 'error',
  errorClass: 'threw',
  attributes: { 'agent.wake_id': 'w1', 'agent.script_outcome': 'failed' },
};

test("a failed script's span is a failure, in our own words", () => {
  expect(failureOf(failedScript)).toEqual({
    kind: 'script',
    name: 'RunCapabilityScript',
    version: 'own',
    step: 'threw',
    errorClass: 'threw',
    ourMessage: 'the script threw while it ran',
    traceId: failedScript.traceId,
    spanId: failedScript.spanId,
    wakeId: 'w1',
    at: failedScript.start,
  });
});

test('a diagnosis starts under the span that failed, when it is known', () => {
  expect(
    failedTraceparent({ traceId: 't'.repeat(32), spanId: 's'.repeat(16) })
  ).toBe(`00-${'t'.repeat(32)}-${'s'.repeat(16)}-01`);
  expect(failedTraceparent({ traceId: 't'.repeat(32) })).toBeUndefined();
  expect(failedTraceparent({})).toBeUndefined();
});

test('anything else is no failure of ours', () => {
  expect(failureOf({ ...failedScript, status: 'ok' })).toBeUndefined();
  expect(failureOf({ ...failedScript, name: 'agent.wake' })).toBeUndefined();
  // A class we don't know (say, an exception's type) isn't one to act on.
  expect(
    failureOf({ ...failedScript, errorClass: 'TypeError' })
  ).toBeUndefined();
});

test('every kind and class has words of its own, from our table', () => {
  const all = failedKinds.flatMap((kind) =>
    errorClasses.map((errorClass) => ourMessage(kind, errorClass))
  );
  expect(new Set(all).size).toBe(failedKinds.length * errorClasses.length);
  for (const words of all) expect(words).toMatch(/^[a-z]/);
});

test('a failed handler or wake is recorded by its event, never its error', () => {
  expect(
    runFailure({
      kind: 'handler',
      event: 'conversations',
      version: '0.2.0',
      timedOut: false,
      at: Temporal.Instant.from('2026-12-01T14:00:00Z'),
    })
  ).toEqual({
    kind: 'handler',
    name: 'conversations',
    version: '0.2.0',
    step: 'handle',
    errorClass: 'threw',
    ourMessage: 'an event handler threw while it ran',
    at: '2026-12-01T14:00:00Z',
  });
  expect(
    runFailure({
      kind: 'wake',
      event: 'schedules',
      version: '0.2.0',
      timedOut: true,
      at: Temporal.Instant.from('2026-12-01T14:00:00Z'),
    })
  ).toMatchObject({
    errorClass: 'timed_out',
    ourMessage: 'a wake was stopped at its time limit',
  });
});

test('records are one checked line each, in a file per UTC day', async () => {
  const disk = memoryDisk();
  const directory = '/agent/state/memory/telemetry/failures';
  const records = telemetryRecords({ disk, join, directory });
  const failed = failureOf(failedScript);
  if (failed === undefined) throw new Error('expected a failure');
  await records.failure(failed);
  await records.failure({ ...failed, at: '2026-12-02T00:00:01Z' });
  const text = (await disk.read(`${directory}/2026-12-01.jsonl`)) ?? '';
  expect(text.trim().split('\n')).toHaveLength(1);
  expect(Object.keys(JSON.parse(text))[0]).toBe('at');
  expect(await disk.read(`${directory}/2026-12-02.jsonl`)).toBeDefined();
  expect((await records.lines()).map((line) => line.at)).toEqual([
    failed.at,
    '2026-12-02T00:00:01Z',
  ]);
});

test("a script's run fails with its process's reason, a stop, or a crash", () => {
  expect(
    scriptFailure({ kind: 'succeeded', output: 1, logs: '' }, false)
  ).toBeUndefined();
  expect(
    scriptFailure(
      { kind: 'failed', error: 'x', logs: '', reason: 'no_main' },
      false
    )
  ).toBe('no_main');
  expect(scriptFailure({ kind: 'failed', error: 'x', logs: '' }, true)).toBe(
    'timed_out'
  );
  expect(scriptFailure({ kind: 'failed', error: 'x', logs: '' }, false)).toBe(
    'crashed'
  );
});
