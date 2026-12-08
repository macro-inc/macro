/**
 * Side questions go to their role's model. The side run's output cap and
 * input estimate are checked against the request payloads Pi itself builds
 * for each API (caught before they are sent, to a port nothing listens on),
 * not hand-written ones.
 */
import { expect, test } from 'bun:test';
import {
  fauxAssistantMessage,
  fauxProvider,
} from '@earendil-works/pi-ai/providers/faux';
import type { AgentSession } from '@earendil-works/pi-coding-agent';
import type { OpenSession } from '../../agent/pi/index.ts';
import { roles } from '../../agent/roles.ts';
import { emptyRuntime } from '../pi.ts';
import { capOutput, estimatedTokens, sideCalls, sideRuns } from '../side.ts';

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

test('a side call records what its caller says the answer decided, never the answer', async () => {
  const runtime = await emptyRuntime();
  const faux = fauxProvider({
    provider: 'google',
    models: [{ id: 'gemini-quick', reasoning: true }],
  });
  runtime.registerNativeProvider(faux.provider);
  const fast = { model: { provider: 'google', id: 'gemini-quick' } } as const;
  const fields: Record<string, string | number | boolean> = {};
  const side = sideCalls({
    roles: {
      ...roles(undefined, 'config/models.json'),
      quick: { ...fast, thinking: 'off' },
    },
    runtime: async () => runtime,
    spend: async () => undefined,
    now: () => 0,
    trace: (_name, run) =>
      run({
        set: (key, value) => {
          fields[key] = value;
        },
        traceparent: () => undefined,
      }),
  });
  faux.setResponses([
    () => fauxAssistantMessage('{"join": true, "reason": "they asked for me"}'),
  ]);

  await side({
    prompt: 'join?',
    role: 'quick',
    timeoutMs: 5_000,
    purpose: 'calls.judge',
    outcome: (answer) => ({
      label: answer.includes('true') ? 'join' : 'stay_out',
      probability: 0.9,
    }),
  });

  expect(fields['agent.side.outcome']).toBe('join');
  expect(fields['agent.side.outcome_probability']).toBe(0.9);
  expect(JSON.stringify(fields)).not.toContain('they asked for me');
});

/** The payload Pi builds for `provider`'s first model of `api`, with thinking off. */
const payloadOf = async (
  provider: 'anthropic' | 'openai' | 'google',
  api: string,
  content: readonly (
    | { readonly type: 'text'; readonly text: string }
    | {
        readonly type: 'image';
        readonly data: string;
        readonly mimeType: string;
      }
  )[]
) => {
  const runtime = await emptyRuntime();
  runtime.registerProvider(provider, {
    baseUrl: 'http://127.0.0.1:9',
    apiKey: 'test',
  });
  const model = runtime
    .getModels(provider)
    .find((candidate) => candidate.api === api);
  if (model === undefined) throw new Error(`no ${provider} model on ${api}`);
  let caught: unknown;
  await runtime.completeSimple(
    model,
    {
      messages: [{ role: 'user', content: [...content], timestamp: 0 }],
    },
    {
      onPayload: (payload) => {
        caught = payload;
        return undefined;
      },
    }
  );
  return { api: model.api, payload: caught };
};

test("the answer's cap goes in the field each API's real request carries", async () => {
  const text = [{ type: 'text', text: 'hello' }] as const;
  const anthropic = await payloadOf('anthropic', 'anthropic-messages', text);
  expect(capOutput(anthropic.api, anthropic.payload, 1_024)?.max_tokens).toBe(
    1_024
  );
  const openai = await payloadOf('openai', 'openai-responses', text);
  expect(capOutput(openai.api, openai.payload, 1_024)?.max_output_tokens).toBe(
    1_024
  );
  const google = await payloadOf('google', 'google-generative-ai', text);
  expect(capOutput(google.api, google.payload, 1_024)?.config).toMatchObject({
    maxOutputTokens: 1_024,
  });
  expect(capOutput('bedrock-converse-stream', {}, 1_024)).toBeUndefined();
});

/** A PNG's first bytes: signature, then a header naming its width and height. */
const pngHeader = (width: number, height: number): string => {
  const bytes = Buffer.alloc(33);
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]).copy(bytes, 0);
  bytes.writeUInt32BE(13, 8);
  bytes.write('IHDR', 12, 'latin1');
  bytes.writeUInt32BE(width, 16);
  bytes.writeUInt32BE(height, 20);
  return Buffer.concat([bytes, Buffer.alloc(3_000)]).toString('base64');
};

test('a real request with a screenshot is estimated by the image size, at the costliest rate, plus the overhead', async () => {
  const small = await payloadOf('anthropic', 'anthropic-messages', [
    { type: 'image', data: pngHeader(300, 300), mimeType: 'image/png' },
  ]);
  const large = await payloadOf('anthropic', 'anthropic-messages', [
    { type: 'image', data: pngHeader(1_536, 1_536), mimeType: 'image/png' },
  ]);
  // 300x300: 258 (one 768 tile) is the costliest; 1536x1536: 1536*1536/750 = 3,146.
  expect(estimatedTokens(small.payload)).toBeGreaterThan(1_000 + 258);
  expect(estimatedTokens(small.payload)).toBeLessThan(1_000 + 258 + 200);
  expect(estimatedTokens(large.payload)).toBeGreaterThan(1_000 + 3_146);
  expect(estimatedTokens(large.payload)).toBeLessThan(1_000 + 3_146 + 200);
});

test('text outside ASCII counts a token a character', () => {
  expect(estimatedTokens({ text: 'a'.repeat(2_990) })).toBe(1_001 + 1_000);
  expect(estimatedTokens({ text: '確認'.repeat(500) })).toBe(
    Math.ceil('{"text":""}'.length / 3) + 1_000 + 1_000
  );
});

test("a model that can't run with thinking off never starts", async () => {
  const opened: OpenSession = async () =>
    ({
      thinkingLevel: 'low',
      dispose: () => undefined,
    }) as unknown as AgentSession;
  const run = sideRuns({
    roles: {
      ...roles(undefined, 'config/models.json'),
      vision: {
        model: { provider: 'anthropic', id: 'thinking-only' },
        thinking: 'off',
      },
    },
    openSession: opened,
    spend: async () => undefined,
    room: async () => 50,
    catalog: async () => ({
      api: 'anthropic-messages',
      cost: { input: 1, output: 5, cacheWrite: 1.25 },
    }),
    cwd: '/nowhere',
  });
  await expect(
    run({
      system: '',
      prompt: '',
      role: 'vision',
      tools: [],
      timeoutMs: 1_000,
      maxTurns: 6,
      purpose: 'test',
      maxOutputTokens: 1_024,
      inputCeilingTokens: 60_000,
    })
  ).rejects.toThrow("can't run with thinking off");
});
