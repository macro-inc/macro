/**
 * A wake on the shipped brain role (GPT-6.2 Sol, low effort) goes through
 * the real relay to the harness's `/brain/openai` gateway on the agent's
 * key, and its reply and cost come back.
 */
import 'temporal-polyfill/global';
import { afterEach, beforeEach, expect, test } from 'bun:test';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { piSessions, relayedRuntime } from '../../../context/pi.ts';
import { startRelay } from '../../../context/relay.ts';
import { sessionFiles } from '../../../context/sessions.ts';
import { startToolHost } from '../../../context/tool-host/index.ts';
import { roles } from '../../roles.ts';
import type { Trace } from '../../trace.ts';
import { agentPi } from '../index.ts';

const apiKey = 'mak_agent_key';
const wakeId = '0190e3b0-0000-7000-8000-0000000000e1';

let root = '';
beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'pi-sol-'));
});
afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

/** OpenAI's streamed Responses answer: one message, then the usage. */
const answer = [
  {
    type: 'response.created',
    response: { id: 'resp_sol', status: 'in_progress' },
  },
  {
    type: 'response.output_item.added',
    output_index: 0,
    item: { type: 'message', id: 'msg_sol', role: 'assistant', content: [] },
  },
  {
    type: 'response.output_text.delta',
    output_index: 0,
    content_index: 0,
    delta: 'hello from Sol',
  },
  {
    type: 'response.output_item.done',
    output_index: 0,
    item: {
      type: 'message',
      id: 'msg_sol',
      role: 'assistant',
      status: 'completed',
      content: [{ type: 'output_text', text: 'hello from Sol' }],
    },
  },
  {
    type: 'response.completed',
    response: {
      id: 'resp_sol',
      status: 'completed',
      service_tier: 'default',
      usage: {
        input_tokens: 3000,
        input_tokens_details: { cached_tokens: 0 },
        output_tokens: 120,
        output_tokens_details: { reasoning_tokens: 20 },
        total_tokens: 3120,
      },
    },
  },
]
  .map((event) => `event: ${event.type}\ndata: ${JSON.stringify(event)}\n\n`)
  .join('');

type Seen = {
  readonly path: string;
  readonly search: string;
  readonly authorization: string | null;
  readonly body: Record<string, unknown>;
};

/** A trace that keeps each span's name and fields. */
const recording = () => {
  const spans: { name: string; fields: Record<string, unknown> }[] = [];
  const trace: Trace = (name, run) => {
    const span: (typeof spans)[number] = { name, fields: {} };
    spans.push(span);
    return run({
      set: (key, value) => {
        span.fields[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  return { spans, trace };
};

test('a wake on the shipped brain role runs on GPT-6.2 Sol at low effort through the relay to /brain/openai on the agent’s key, and its reply and cost come back', async () => {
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
        body: (await request.json()) as Record<string, unknown>,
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
    // The package's own roles, with no teammate override.
    const shipped = roles(undefined, 'config/models.json');
    const runtime = relayedRuntime(relay);
    const { spans, trace } = recording();
    const agent = agentPi({
      roles: shipped,
      screenDriver: async () => 'agent',
      status: {
        started: () => undefined,
        tool: () => undefined,
        ended: () => undefined,
      },
      openSession: piSessions({
        runtime: () => runtime,
        agentDirectory: join(root, 'pi'),
        skills: [],
        time: {
          now: () => Temporal.Instant.from('2026-12-03T17:04:00Z'),
          ownerZone: async () => undefined,
          askOwner: true,
        },
      }),
      sessions: sessionFiles({
        directory: join(root, 'sessions'),
        cwd: root,
        join,
        now: () => Temporal.Now.instant().toString(),
      }),
      toolHost: (environment) => startToolHost({ sandbox: [], environment }),
      profile: () => ({
        budgetUsd: 5,
        timeoutMs: 60_000,
        cwd: root,
        directories: [],
      }),
      environment: async () => ({ PATH: process.env.PATH }),
      after: () => () => undefined,
      clock: { now: () => Temporal.Now.instant() },
      guards: [],
      record: async () => undefined,
      wakeId: () => wakeId,
      billing: { finish: async () => undefined },
      trace,
      // One wake and no job: nothing to steer.
      notes: async () => undefined,
      running: { started: async () => {}, ended: async () => {} },
    });

    const woke = await agent.wake({
      request: 'say hello',
      systemPrompt: 'You are a teammate.',
      event: { name: 'conversations', payload: {} },
      state: {
        code: {
          catalog: '',
          script: { file: join(root, 'script.ts'), name: 'Script' },
          describe: async () => '',
          execute: async () => ({ kind: 'succeeded', output: 1, logs: '' }),
        },
      },
    });

    expect(woke).toMatchObject({ kind: 'done', reply: 'hello from Sol' });
    expect(seen).toHaveLength(1);
    const [call] = seen;
    expect(call?.path).toBe('/brain/openai/v1/responses');
    expect(call?.search).toBe('');
    // The relay swaps its capability for the agent's key; the capability
    // never reaches Macro.
    expect(call?.authorization).toBe(`Bearer ${apiKey}`);
    expect(JSON.stringify(call?.body)).not.toContain(relay.token);
    expect(call?.body).toMatchObject({
      model: 'gpt-6.2-sol',
      stream: true,
      store: false,
    });
    // Pi keeps `reasoning.effort` fixed, for the prompt cache, and sets the
    // role's level with a `configuration_update` input item.
    expect(call?.body.input).toContainEqual({
      type: 'configuration_update',
      reasoning: { effort: 'medium' },
    });
    // Priced from Pi's catalog: 3,000 in and 120 out at Sol's rates
    // (dollars per million tokens).
    const rates = (await runtime).getModel('openai', 'gpt-6.2-sol')?.cost;
    expect(rates?.input).toBeGreaterThan(0);
    const wake = spans.find(({ name }) => name === 'agent.wake')?.fields;
    expect(wake).toMatchObject({
      'agent.role': 'brain',
      'agent.model': 'openai/gpt-6.2-sol',
      'agent.thinking': 'medium',
    });
    expect(wake?.['agent.cost_usd']).toBeCloseTo(
      (3000 * (rates?.input ?? 0) + 120 * (rates?.output ?? 0)) / 1_000_000,
      9
    );
  } finally {
    relay.stop();
    harness.stop(true);
  }
});
