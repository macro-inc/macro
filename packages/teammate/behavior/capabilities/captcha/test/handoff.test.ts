import { expect, test } from 'bun:test';
import { isHandOff, nextStep, outcomeLine } from '../index.ts';

test('a check that goes to a person is the agent’s one message: no outcome line from code', () => {
  for (const outcome of [
    { outcome: 'unsupported', provider: 'hcaptcha' },
    { outcome: 'stillChallenged' },
    { outcome: 'solverFailed' },
    { outcome: 'timeout' },
  ] as const) {
    expect(isHandOff(outcome)).toBe(true);
    expect(outcomeLine(outcome, 'example.com')).toBeUndefined();
  }
  expect(isHandOff({ outcome: 'solved', evidence: 'navigated' })).toBe(false);
  expect(outcomeLine({ outcome: 'injected' }, 'example.com')).toBe(
    'Answered the human check on example.com; checking that the page took it.'
  );
});

test('a hand-off says why in our own words, then asks for one message with the screen link', () => {
  expect({
    unsupported: nextStep({ outcome: 'unsupported', provider: 'hcaptcha' }),
    paused: nextStep({ outcome: 'budgetExceeded', limit: 'hourly' }),
    notCleared: nextStep({ outcome: 'stillChallenged' }),
  }).toMatchSnapshot();
});

test('a solver names why by key, in place of the outcome’s own', () => {
  expect(
    nextStep({ outcome: 'solverFailed', why: 'unsupported' }).startsWith(
      'This kind of human check is one a person has to complete. '
    )
  ).toBe(true);
});

test('with tries left, a check that may clear on a fresh challenge is tried again; one no solver takes, or a spent cap, goes to a person at once', () => {
  expect(nextStep({ outcome: 'stillChallenged' }, 2)).toBe(
    'The solver could not clear this check. Try it again yourself: reload the page for a fresh check, then call solveCaptcha again (2 more tries for this page). Only once none are left, hand it to your owner.'
  );
  expect(nextStep({ outcome: 'injected' }, 1)).toContain(
    'reload the page for a fresh check and call solveCaptcha again (1 more try for this page)'
  );
  for (const outcome of [
    { outcome: 'unsupported', provider: 'hcaptcha' },
    { outcome: 'budgetExceeded', limit: 'daily' },
    { outcome: 'tooManyTries' },
  ] as const)
    expect(nextStep(outcome, 2)).toBe(nextStep(outcome));
  expect(nextStep({ outcome: 'stillChallenged' })).toContain(
    'unless your owner asks you to try again'
  );
});
