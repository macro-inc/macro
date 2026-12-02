import { expect, test } from 'bun:test';
import { bestOutcome } from '../index.ts';

test('a solved attempt stands; otherwise the last attempt says what the page is like now', () => {
  expect(
    bestOutcome([
      { outcome: 'solved', evidence: 'challengeGone' },
      { outcome: 'noChallenge' },
    ])
  ).toEqual({ outcome: 'solved', evidence: 'challengeGone' });
  expect(
    bestOutcome([{ outcome: 'injected' }, { outcome: 'ownerDriving' }])
  ).toEqual({ outcome: 'ownerDriving' });
  expect(bestOutcome([])).toBeUndefined();
});
