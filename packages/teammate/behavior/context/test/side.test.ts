import { expect, test } from 'bun:test';
import {
  fauxAssistantMessage,
  fauxProvider,
} from '@earendil-works/pi-ai/providers/faux';
import { roles } from '../../agent/roles.ts';
import { emptyRuntime } from '../pi.ts';
import { sideCalls } from '../side.ts';

test("a side question goes to its role's model, at its role's reasoning", async () => {
  const runtime = await emptyRuntime();
  const faux = fauxProvider({
    provider: 'google',
    models: [{ id: 'gemini-quick', reasoning: true }],
  });
  runtime.registerNativeProvider(faux.provider);
  const fast = { model: { provider: 'google', id: 'gemini-quick' } } as const;
  const side = sideCalls({
    roles: {
      ...roles(undefined, 'config/models.json'),
      quick: { ...fast, thinking: 'off' },
      vision: { ...fast, thinking: 'minimal' },
    },
    runtime: async () => runtime,
    spend: async () => undefined,
    now: () => 0,
  });
  const seen: { model: string; reasoning?: string }[] = [];
  faux.setResponses(
    ['yes', 'a cat'].map((reply) => (_context, options, _state, model) => {
      seen.push({ model: model.id, reasoning: options?.reasoning });
      return fauxAssistantMessage(reply);
    })
  );
  const asked = { timeoutMs: 5_000, purpose: 'test' };
  expect(await side({ ...asked, prompt: 'join?', role: 'quick' })).toBe('yes');
  expect(await side({ ...asked, prompt: 'what is it?', role: 'vision' })).toBe(
    'a cat'
  );
  expect(seen).toEqual([
    { model: 'gemini-quick', reasoning: undefined },
    { model: 'gemini-quick', reasoning: 'minimal' },
  ]);
});
