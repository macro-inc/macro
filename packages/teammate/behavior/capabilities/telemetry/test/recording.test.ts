import { expect, test } from 'bun:test';
import type { Agent } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { channel } from '@macro-inc/muppet/core/event';
import { parallel } from '@macro-inc/muppet/runtimes/parallel';
import {
  type SpanRecord,
  spanRing,
} from '@macro-inc/muppet/utilities/telemetry';
import { watchedRing } from '../../../context/telemetry.ts';
import { join, memoryDisk } from '../../../context/test/fakes.ts';
import { telemetryHandlers } from '../../../events/handlers/telemetry.ts';
import { watchFailures } from '../context.ts';
import {
  type CapabilityFailed,
  scriptSpan,
  telemetryRecords,
} from '../failures.ts';

const directory = '/agent/state/memory/telemetry/failures';
/** Recording never wakes the agent. */
const nobody: Agent = {
  wake: async () => {
    throw new Error('recording a failure woke the agent');
  },
};

const span = (extra: Partial<SpanRecord>): SpanRecord => ({
  traceId: 't1',
  spanId: 's1',
  name: scriptSpan,
  start: '2026-12-01T14:00:00Z',
  durationMs: 10,
  status: 'error',
  errorClass: 'threw',
  attributes: { 'agent.wake_id': 'w1' },
  ...extra,
});

/** Lets everything already resolved run, without any time passing. */
const settle = async (): Promise<void> => {
  for (let turn = 0; turn < 50; turn += 1)
    await new Promise<void>((resolve) => setImmediate(resolve));
};

test('a failed script is recorded once its span ends; other spans are not', async () => {
  const disk = memoryDisk();
  const ring = watchedRing(
    spanRing({
      clock: { now: () => Temporal.Instant.from('2026-12-01T14:01:00Z') },
    }),
    () => undefined
  );
  const failures = channel<CapabilityFailed>();
  const lost: unknown[] = [];
  watchFailures(ring, failures.push, (error) => lost.push(error));
  const runtime = behavior()
    .decorate({
      telemetryRecords: telemetryRecords({ disk, join, directory }),
      agent: nobody,
    })
    .use(
      telemetryHandlers({ sources: { capabilityFailures: failures.source } })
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
  await settle();
  ring.record(span({}));
  ring.record(span({ spanId: 's2', status: 'ok', errorClass: undefined }));
  ring.record(span({ spanId: 's3', name: 'agent.wake' }));
  ring.record(span({ spanId: 's4', errorClass: 'timed_out' }));
  // The runtime still runs; a rejection of it would surface here.
  await Promise.race([runtime, settle()]);
  failures.close();
  expect(lost).toEqual([]);
  const lines = await telemetryRecords({ disk, join, directory }).lines();
  expect(lines.map((line) => line.errorClass)).toEqual(['threw', 'timed_out']);
  expect(lines[0]).toMatchObject({
    kind: 'script',
    traceId: 't1',
    wakeId: 'w1',
    ourMessage: 'the script threw while it ran',
  });
});

test('a watcher that throws never breaks recording the span, and is told of', () => {
  const failed: unknown[] = [];
  const ring = watchedRing(
    spanRing({
      clock: { now: () => Temporal.Instant.from('2026-12-01T14:01:00Z') },
    }),
    (error) => failed.push(error)
  );
  ring.watch(() => {
    throw new Error('broken watcher');
  });
  ring.record(span({}));
  expect(ring.recent()).toHaveLength(1);
  expect(failed).toEqual([new Error('broken watcher')]);
});
