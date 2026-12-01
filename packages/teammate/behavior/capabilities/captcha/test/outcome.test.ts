import { expect, test } from 'bun:test';
import { fallbackTrigger, tokenStillFresh } from '../fallback.ts';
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

test('the fallback takes over only where a short look at the page can help', () => {
  expect(fallbackTrigger({ outcome: 'stillChallenged' })).toBe(
    'stillChallenged'
  );
  expect(fallbackTrigger({ outcome: 'injected' })).toBe('injected');
  expect(
    fallbackTrigger({
      outcome: 'unsupported',
      provider: 'siteOwn',
      puzzle: 'imageTiles',
    })
  ).toBe('unsupported');
  expect(
    fallbackTrigger({ outcome: 'unsupported', provider: 'hcaptcha' })
  ).toBeUndefined();
  expect(fallbackTrigger({ outcome: 'ownerDriving' })).toBeUndefined();
  expect(
    fallbackTrigger({ outcome: 'budgetExceeded', limit: 'daily' })
  ).toBeUndefined();
  expect(fallbackTrigger({ outcome: 'refused', status: 403 })).toBeUndefined();
  expect(
    fallbackTrigger({ outcome: 'vendorError', kind: 'unavailable' })
  ).toBeUndefined();
  expect(fallbackTrigger({ outcome: 'noChallenge' })).toBeUndefined();
  expect(
    fallbackTrigger({ outcome: 'solved', evidence: 'challengeGone' })
  ).toBeUndefined();
});

test('a token is worth submitting for 90 seconds after it went in, not after', () => {
  expect(tokenStillFresh(1_000, 1_000)).toBe(true);
  expect(tokenStillFresh(1_000, 90_999)).toBe(true);
  expect(tokenStillFresh(1_000, 91_000)).toBe(false);
});
