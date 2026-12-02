import { expect, test } from 'bun:test';
import type { EventContext } from '@macro-inc/muppet/core/agent';
import { inLane, wakes } from '../wakes.ts';

const event = (payload: unknown): EventContext => ({
  name: 'digests',
  payload,
});

test("a wake started in a job's lane is that job's; any other wake has none", async () => {
  const registry = wakes();
  // As the agent does: it records the wake when it starts, a step later.
  const wake = async (id: string) => {
    await Promise.resolve();
    registry.started(event({}), id);
  };
  await inLane(
    { jobId: 'j1', computer: false, attempt: 1, failedRuns: 0 },
    () => wake('w1')
  );
  await Promise.all([
    inLane(
      { jobId: 'j2', computer: true, role: 'deep', attempt: 3, failedRuns: 2 },
      () => wake('w2')
    ),
    wake('w3'),
  ]);
  expect(registry.lane('w1')).toEqual({
    jobId: 'j1',
    computer: false,
    attempt: 1,
    failedRuns: 0,
  });
  expect(registry.lane('w2')).toEqual({
    jobId: 'j2',
    computer: true,
    role: 'deep',
    attempt: 3,
    failedRuns: 2,
  });
  expect(registry.lane('w3')).toBeUndefined();
});

test('the payload still names its latest wake', () => {
  const registry = wakes();
  const payload = {};
  registry.started(event(payload), 'w1');
  expect(registry.of(payload)).toBe('w1');
});
