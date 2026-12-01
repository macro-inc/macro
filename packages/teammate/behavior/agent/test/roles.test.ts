import { expect, test } from 'bun:test';
import { roles, wakeRole } from '../roles.ts';

const file = 'config/models.json';

test("the package's roles: the brain thinks little, deep thinks hard, quick is Hydrogen, decide is Jev", () => {
  expect(roles(undefined, file)).toEqual({
    brain: {
      model: { provider: 'anthropic', id: 'claude-opus-5-5' },
      thinking: 'low',
    },
    quick: {
      model: { provider: 'google', id: 'gemini-4-hydrogen' },
      thinking: 'off',
    },
    vision: {
      model: { provider: 'anthropic', id: 'claude-haiku-5-5' },
      thinking: 'off',
    },
    deep: {
      model: { provider: 'anthropic', id: 'claude-opus-5-5' },
      thinking: 'high',
    },
    decide: { model: 'macro/jev' },
    escalation: { afterFailedRuns: 2 },
  });
});

test("a teammate's file replaces the roles it names, whole, and keeps the rest", () => {
  const chosen = roles(
    JSON.stringify({
      brain: { model: 'openai/gpt-test', thinking: 'medium' },
      escalation: { afterFailedRuns: 1 },
    }),
    file
  );
  expect(chosen.brain).toEqual({
    model: { provider: 'openai', id: 'gpt-test' },
    thinking: 'medium',
  });
  expect(chosen.escalation).toEqual({ afterFailedRuns: 1 });
  expect(chosen.quick).toEqual(roles(undefined, file).quick);
});

test('a wrong file fails loudly: an unknown role, a model with no provider, a level Pi has no name for, a half role', () => {
  for (const wrong of [
    { fast: { model: 'google/gemini-4-hydrogen', thinking: 'off' } },
    { brain: { model: 'claude-opus-5-5', thinking: 'low' } },
    { brain: { model: 'anthropic/claude-opus-5-5', thinking: 'some' } },
    { brain: { model: 'anthropic/claude-opus-5-5' } },
    { decide: { model: 'google/gemini-4-hydrogen' } },
  ])
    expect(() => roles(JSON.stringify(wrong), file)).toThrow(
      'config/models.json is not valid'
    );
});

test('a wake runs on the brain; a job goes deep once enough of its runs failed', () => {
  const escalation = { escalation: { afterFailedRuns: 2 } };
  expect(wakeRole(escalation, { job: false, failedRuns: 5 })).toBe('brain');
  expect(wakeRole(escalation, { job: true, failedRuns: 1 })).toBe('brain');
  expect(wakeRole(escalation, { job: true, failedRuns: 2 })).toBe('deep');
  expect(
    wakeRole(escalation, { job: true, failedRuns: 2, asked: 'brain' })
  ).toBe('deep');
  expect(
    wakeRole(escalation, { job: true, failedRuns: 2, asked: 'quick' })
  ).toBe('quick');
  expect(
    wakeRole(escalation, { job: true, failedRuns: 0, asked: 'deep' })
  ).toBe('deep');
});
