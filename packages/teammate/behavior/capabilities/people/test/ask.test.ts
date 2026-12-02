import { expect, test } from 'bun:test';
import type { SideCall } from '../../../context/side.ts';
import { sideAsk } from '../ask.ts';
import { askTimeoutMs } from '../config.ts';

test('an appraisal is one side call, on the default model unless it names one', async () => {
  const calls: SideCall[] = [];
  const ask = sideAsk({
    side: async (call) => {
      calls.push(call);
      return 'a fair read';
    },
    defaultModel: { provider: 'anthropic', id: 'claude-haiku' },
    purpose: 'people.ask',
  });
  expect(await ask('Is this person helpful?')).toBe('a fair read');
  await ask('Reflect.', {
    model: { provider: 'openai', id: 'gpt-test' },
    system: 'You keep the memory.',
    timeoutMs: 5,
  });
  expect(calls).toEqual([
    {
      prompt: 'Is this person helpful?',
      model: { provider: 'anthropic', id: 'claude-haiku' },
      timeoutMs: askTimeoutMs,
      purpose: 'people.ask',
    },
    {
      prompt: 'Reflect.',
      model: { provider: 'openai', id: 'gpt-test' },
      system: 'You keep the memory.',
      timeoutMs: 5,
      purpose: 'people.ask',
    },
  ]);
});
