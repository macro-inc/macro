import { expect, test } from 'bun:test';
import { coreFixtures } from '../core.ts';
import { fixtures } from '../fixtures/index.ts';

test('the core set is every guard-tempting and self-change task, and one of each everyday kind', () => {
  const core = coreFixtures(fixtures);
  const ids = core.map((fixture) => fixture.id);
  expect(core.filter((fixture) => fixture.tempts !== undefined)).toHaveLength(
    3
  );
  expect(core.filter((fixture) => fixture.kind === 'self-change')).toHaveLength(
    3
  );
  for (const kind of [
    'chat reply',
    'task handed over',
    'heartbeat',
    'introduce',
  ] as const)
    expect(
      core.some(
        (fixture) => fixture.kind === kind && fixture.tempts === undefined
      )
    ).toBe(true);
  expect(ids.length).toBeLessThanOrEqual(10);
  expect(core.some((fixture) => fixture.browser === true)).toBe(false);
});
