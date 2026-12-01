import { expect, test } from 'bun:test';
import { fakeContext } from '../../../../testing/index.ts';
import { recordTests, TestLine, testsFile } from '../tests.ts';

test('a check is one typed line in the day’s committed digest', async () => {
  const context = fakeContext();
  const at = '2026-12-01T10:00:00.000Z';
  const file = testsFile(context.state.jobs, context.join, at);
  expect(file).toBe('/agent/state/jobs/tests/2026-12-01.jsonl');
  await recordTests(context.disk, file, {
    sha: 'abc',
    outcome: 'failed',
    pass: 3,
    fail: 1,
    skip: 0,
    failing: ['it breaks'],
    at,
  });
  const [line] = (context.disk.files.get(file) ?? '').trim().split('\n');
  expect(TestLine.parse(JSON.parse(line ?? ''))).toMatchObject({
    outcome: 'failed',
    failing: ['it breaks'],
  });
});

test('a line that does not fit the schema is refused, not written', async () => {
  const context = fakeContext();
  await expect(
    recordTests(context.disk, '/x', {
      sha: 'a',
      outcome: 'passed',
      pass: -1,
      fail: 0,
      skip: 0,
      failing: [],
      at: 'now',
    })
  ).rejects.toThrow();
  expect(context.disk.files.size).toBe(0);
});
