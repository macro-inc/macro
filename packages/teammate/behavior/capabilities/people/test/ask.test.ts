import { expect, test } from 'bun:test';
import type { SideCall } from '../../../context/side.ts';
import { sideAsk } from '../ask.ts';
import { askTimeoutMs } from '../config.ts';

test("an appraisal is one side call, on the people area's role", async () => {
  const calls: SideCall[] = [];
  const ask = sideAsk({
    side: async (call) => {
      calls.push(call);
      return 'a fair read';
    },
    role: 'quick',
    purpose: 'people.ask',
  });
  expect(await ask('Is this person helpful?')).toBe('a fair read');
  await ask('Reflect.', { system: 'You keep the memory.', timeoutMs: 5 });
  expect(calls).toEqual([
    {
      prompt: 'Is this person helpful?',
      role: 'quick',
      timeoutMs: askTimeoutMs,
      purpose: 'people.ask',
    },
    {
      prompt: 'Reflect.',
      role: 'quick',
      system: 'You keep the memory.',
      timeoutMs: 5,
      purpose: 'people.ask',
    },
  ]);
});
