/**
 * What Claude Code is given and what a wake records, pinned as snapshots: the
 * pieces both brains share (`wake.ts`) must leave Claude's wire unchanged.
 */
import { expect, test } from 'bun:test';
import type {
  HookCallbackMatcher,
  HookInput,
  Options,
  SDKMessage,
} from '@anthropic-ai/claude-agent-sdk';
import { agentClaude } from '../claude.ts';
import { packagedPlugin } from '../skills.ts';
import { capabilityServer } from '../wake.ts';

const wakeId = '0190e3b0-0000-7000-8000-0000000000aa';

const wake = {
  request: 'say hello',
  systemPrompt: 'You are an agent.',
  event: { name: 'conversations', payload: { channelId: 'c1', text: 'hi' } },
  state: {
    code: {
      catalog: '',
      script: { file: '/w/behavior/index.ts', name: 'Script' },
      describe: async (names: readonly string[]) => `docs of ${names.join()}`,
      execute: async () => ({
        kind: 'failed' as const,
        error: 'type errors',
        logs: '',
      }),
    },
  },
};

const result = {
  type: 'result',
  subtype: 'success',
  duration_ms: 1200,
  duration_api_ms: 1000,
  is_error: false,
  num_turns: 3,
  result: 'hello',
  stop_reason: 'end_turn',
  total_cost_usd: 0.25,
  usage: {
    input_tokens: 1,
    output_tokens: 1,
    cache_creation_input_tokens: 0,
    cache_read_input_tokens: 0,
    cache_creation: {
      ephemeral_1h_input_tokens: 0,
      ephemeral_5m_input_tokens: 0,
    },
    fallback_credit: null,
    inference_geo: 'us',
    iterations: [],
    output_tokens_details: { thinking_tokens: 0 },
    server_tool_use: { web_fetch_requests: 0, web_search_requests: 0 },
    service_tier: 'standard',
    speed: 'standard',
  },
  modelUsage: {},
  permission_denials: [],
  uuid: '0190e3b0-0000-7000-8000-0000000000ab',
  session_id: 'session-1',
} satisfies Extract<SDKMessage, { type: 'result'; subtype: 'success' }>;

const run = async () => {
  const calls: { prompt: string; options: Options }[] = [];
  const recorded: object[] = [];
  const agent = agentClaude({
    query: ({ prompt, options }) => {
      calls.push({ prompt, options: options ?? {} });
      return (async function* () {
        yield result;
      })();
    },
    claude: () => '/bin/claude',
    screenDriver: async () => 'agent',
    status: {
      started: () => undefined,
      tool: () => undefined,
      ended: () => undefined,
    },
    mcpServers: {},
    model: 'claude-test',
    profile: () => ({
      budgetUsd: 2,
      timeoutMs: 60_000,
      cwd: '/w',
      directories: ['/extra'],
    }),
    environment: async () => ({ PATH: '/bin' }),
    after: () => () => undefined,
    guards: [
      {
        name: 'no-rm',
        check: ({ tool, input }) =>
          tool === 'Bash' && JSON.stringify(input).includes('rm ')
            ? 'never remove'
            : undefined,
      },
    ],
    record: async (entry) => {
      recorded.push(entry);
    },
    wakeId: () => wakeId,
  });
  const woke = await agent.wake(wake);
  const [call] = calls;
  if (call === undefined) throw new Error('no query');
  return { woke, call, recorded };
};

const registered = (options: Options) => {
  const server = options.mcpServers?.[capabilityServer];
  if (server === undefined || !('instance' in server))
    throw new Error('no capability server');
  const tools: unknown = Reflect.get(server.instance, '_registeredTools');
  if (typeof tools !== 'object' || tools === null) throw new Error('no tools');
  return Object.entries(tools).map(([name, entry]) => {
    const shape: unknown = Reflect.get(
      Reflect.get(Reflect.get(entry, 'inputSchema') ?? {}, 'def') ?? {},
      'shape'
    );
    const handler: unknown = Reflect.get(entry, 'handler');
    return {
      name,
      description: Reflect.get(entry, 'description'),
      inputs: Object.keys(shape ?? {}),
      handler,
    };
  });
};

const preToolUse = (options: Options): HookCallbackMatcher['hooks'][number] => {
  const hook = options.hooks?.PreToolUse?.[0]?.hooks[0];
  if (hook === undefined) throw new Error('no PreToolUse hook');
  return hook;
};

test("Claude Code's prompt and options", async () => {
  const { call, woke } = await run();
  const { abortController, hooks, mcpServers, plugins, ...options } =
    call.options;
  expect(woke).toEqual({ kind: 'done', reply: 'hello' });
  expect(call.prompt).toMatchSnapshot();
  expect(options).toMatchSnapshot();
  // The packaged skills, by where they are, which is the checkout's own.
  expect(plugins).toEqual([{ type: 'local', path: packagedPlugin }]);
  expect(Object.keys(hooks ?? {})).toMatchSnapshot();
});

test('the capability tools Claude Code is given, and what they answer', async () => {
  const { call } = await run();
  const tools = registered(call.options);
  expect(
    tools.map(({ name, description, inputs }) => ({
      name,
      description,
      inputs,
    }))
  ).toMatchSnapshot();
  const answers = await Promise.all(
    tools.map(({ handler, name }) =>
      typeof handler === 'function'
        ? handler(
            name === 'RunCapabilityScript'
              ? { source: 'export const main = () => 1' }
              : { names: ['chat', 'later'] },
            {}
          )
        : undefined
    )
  );
  expect(answers).toMatchSnapshot();
});

test('a guard refuses a tool call through the PreToolUse hook', async () => {
  const { call } = await run();
  const hook = preToolUse(call.options);
  const input = (command: string): HookInput => ({
    hook_event_name: 'PreToolUse',
    tool_name: 'Bash',
    tool_input: { command },
    tool_use_id: 'toolu_1',
    session_id: 'session-1',
    transcript_path: '/t',
    cwd: '/w',
  });
  const signal = new AbortController().signal;
  expect(
    await hook(input('rm -rf /'), 'toolu_1', { signal })
  ).toMatchSnapshot();
  expect(await hook(input('ls'), 'toolu_1', { signal })).toEqual({});
});

test('what a wake records for the ledger', async () => {
  const { recorded } = await run();
  expect(recorded).toMatchSnapshot();
});
