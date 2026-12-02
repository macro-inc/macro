import { expect, test } from 'bun:test';
import { fakeContext } from '../../../../testing/index.ts';
import { recordTests, TestLine, testsFile, workLogRow } from '../tests.ts';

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

const line = (over: Partial<TestLine> = {}): TestLine => ({
  sha: 'abc123',
  outcome: 'failed',
  pass: 9,
  fail: 2,
  skip: 1,
  failing: ['one', 'two'],
  at: '2026-12-01T10:00:00.000Z',
  ...over,
});

test('the work log row carries the digest line without its time, and the same commit and outcome is the same row', () => {
  const row = workLogRow(line());
  expect(row).toEqual({
    id: row.id,
    kind: 'tests',
    summary: '9 passed, 2 failed',
    detail: {
      sha: 'abc123',
      outcome: 'failed',
      pass: 9,
      fail: 2,
      skip: 1,
      failing: ['one', 'two'],
    },
  });
  expect(row.id).toMatch(/^[0-9a-f-]{36}$/);
  expect(workLogRow(line({ pass: 10 })).id).toBe(row.id);
  expect(workLogRow(line({ outcome: 'passed' })).id).not.toBe(row.id);
});

test('an untested line says why, and a detail past the harness limit loses failing names from the end, never the counts', () => {
  const untested = workLogRow(
    line({
      outcome: 'untested',
      pass: 0,
      fail: 0,
      skip: 0,
      failing: [],
      reason: 'x/index.ts is new',
    })
  );
  expect(untested.summary).toBe('untested: x/index.ts is new');
  expect(untested.detail).toMatchObject({ reason: 'x/index.ts is new' });

  const names = Array.from(
    { length: 20 },
    (_, index) => `${index}:${'n'.repeat(190)}`
  );
  const row = workLogRow(line({ failing: names }));
  const detail = row.detail as { failing: string[]; fail: number };
  expect(
    new TextEncoder().encode(JSON.stringify(row.detail)).length
  ).toBeLessThanOrEqual(2048);
  expect(detail.failing.length).toBeLessThan(20);
  expect(detail.failing[0]).toBe(names[0]);
  expect(detail.fail).toBe(2);
});
