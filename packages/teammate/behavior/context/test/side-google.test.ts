import { expect, test } from 'bun:test';
import { roles } from '../../agent/roles.ts';
import { mainLoopHeader } from '../../agent/wake.ts';
import { inWake } from '../../agent/wakes.ts';
import { relayedRuntime } from '../pi.ts';
import { startRelay } from '../relay.ts';
import { sideCalls } from '../side.ts';
import { wakeHeader } from '../wake-header.ts';

const apiKey = 'mak_agent_key';
const wakeId = '0190e3b0-0000-7000-8000-0000000000c1';
const scriptWakeId = '0190e3b0-0000-7000-8000-0000000000c2';

/** Gemini's streamed answer: one chunk with the text, its finish reason and its usage. */
const answer = `data: ${JSON.stringify({
  candidates: [
    {
      content: { role: 'model', parts: [{ text: 'yes' }] },
      finishReason: 'STOP',
    },
  ],
  usageMetadata: {
    promptTokenCount: 1000,
    candidatesTokenCount: 200,
    totalTokenCount: 1200,
  },
  modelVersion: 'gemini-4-hydrogen',
  responseId: 'resp_hydrogen',
})}\r\n\r\n`;

type Seen = {
  readonly path: string;
  readonly search: string;
  readonly authorization: string | null;
  readonly googleKey: string | null;
  readonly wake: string | null;
  readonly loop: string | null;
  readonly body: unknown;
};

test('a quick question, on the shipped quick role, goes to Gemini 4 Hydrogen through the relay to /brain/google on the agent’s key, and its answer and cost come back', async () => {
  // Macro's harness, as the relay reaches it at `Addresses.brain`.
  const seen: Seen[] = [];
  const harness = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch: async (request) => {
      const url = new URL(request.url);
      seen.push({
        path: url.pathname,
        search: url.search,
        authorization: request.headers.get('authorization'),
        googleKey: request.headers.get('x-goog-api-key'),
        wake: request.headers.get(wakeHeader),
        loop: request.headers.get(mainLoopHeader.name),
        body: await request.json(),
      });
      return new Response(answer, {
        headers: { 'content-type': 'text/event-stream' },
      });
    },
  });
  const relay = startRelay({
    targets: {},
    speech: 'ws://127.0.0.1:1/speech',
    brain: `${harness.url.origin}/brain`,
    apiKey,
    gate: async () => undefined,
  });
  try {
    const spent: object[] = [];
    // The package's own roles, with no teammate override.
    const options: Parameters<typeof sideCalls>[0] = {
      roles: roles(undefined, 'config/models.json'),
      runtime: () => relayedRuntime(relay),
      spend: async (entry) => {
        spent.push(entry);
      },
      now: () => 0,
    };
    const side = sideCalls(options);
    const scriptSide = sideCalls({ ...options, scriptWakeId });

    const judge: Parameters<typeof side>[0] = {
      prompt: 'Should we join this meeting?',
      role: 'quick',
      timeoutMs: 10_000,
      purpose: 'calls.judge',
    };
    const reply = await inWake(wakeId, () => side(judge));
    await side(judge);
    await scriptSide(judge);

    expect(reply).toBe('yes');
    expect(seen.map((call) => call.wake)).toEqual([wakeId, null, scriptWakeId]);
    expect(seen.map((call) => call.loop)).toEqual([null, null, null]);
    const [call] = seen;
    expect(call?.path).toBe(
      '/brain/google/v1beta/models/gemini-4-hydrogen:streamGenerateContent'
    );
    expect(call?.search).toBe('?alt=sse');
    // The relay swaps its capability for the agent's key; the capability
    // never reaches Macro.
    expect(call?.authorization).toBe(`Bearer ${apiKey}`);
    expect(call?.googleKey).toBeNull();
    expect(JSON.stringify(call?.body)).not.toContain(relay.token);
    expect(call?.body).toMatchObject({
      contents: [
        {
          role: 'user',
          parts: [{ text: 'Should we join this meeting?' }],
        },
      ],
    });
    // Priced from Pi's catalog: 1,000 in and 200 out at Hydrogen's rates
    // (dollars per million tokens).
    const rates = (await relayedRuntime(relay)).getModel(
      'google',
      'gemini-4-hydrogen'
    )?.cost;
    expect(rates?.input).toBeGreaterThan(0);
    const charge = {
      event: 'calls.judge',
      cost_usd: expect.closeTo(
        (1000 * (rates?.input ?? 0) + 200 * (rates?.output ?? 0)) / 1_000_000,
        9
      ),
    };
    expect(spent).toEqual([charge, charge, charge]);
  } finally {
    relay.stop();
    harness.stop(true);
  }
});
