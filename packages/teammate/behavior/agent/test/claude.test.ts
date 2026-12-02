import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { PassThrough } from 'node:stream';
import type { Options, SDKMessage } from '@anthropic-ai/claude-agent-sdk';
import { agentClaude, capabilityServer, mainLoop } from '../claude.ts';
import { packagedPlugin } from '../skills.ts';

const wake = {
  request: 'say hello',
  systemPrompt: 'You are an agent.',
  event: { name: 'conversations', payload: {} },
  state: {
    code: {
      catalog: '',
      script: { file: '/w/behavior/index.ts', name: 'Script' },
      describe: async () => '',
      execute: async () => ({
        kind: 'succeeded' as const,
        output: 1,
        logs: '',
      }),
    },
  },
};

/** A `query` that records its options and ends without a result. */
const recording = () => {
  const calls: Options[] = [];
  return {
    calls,
    query: (params: {
      readonly prompt: string;
      readonly options?: Options;
    }) => {
      calls.push(params.options ?? {});
      return (async function* (): AsyncGenerator<SDKMessage, void> {})();
    },
  };
};

const computer = {
  type: 'stdio' as const,
  command: '/bin/computer-use-linux',
  args: ['--display', ':1'],
  env: { DISPLAY: ':1' },
};

const agentOptions: Omit<Parameters<typeof agentClaude>[0], 'query'> = {
  claude: () => '/run/current-system/sw/bin/claude',
  mcpServers: { computer },
  model: 'claude-test',
  profile: () => ({
    budgetUsd: 1,
    timeoutMs: 60_000,
    cwd: '/w',
    directories: [],
  }),
  environment: async () => ({
    PATH: '/bin',
    ANTHROPIC_BASE_URL: 'https://egress/brain/anthropic',
    GH_TOKEN: undefined,
  }),
  after: () => () => undefined,
  guards: [],
  screenDriver: async () => 'agent',
  record: async () => undefined,
  wakeId: () => '0190e3b0-0000-7000-8000-00000000000f',
};

const agentWith = (query: ReturnType<typeof recording>['query']) =>
  agentClaude({ ...agentOptions, query });

/** A process that never says anything: the test only looks at how it was spawned. */
const fakeProcess = {
  stdin: new PassThrough(),
  stdout: new PassThrough(),
  killed: false,
  exitCode: null,
  kill: () => true,
  on: () => undefined,
  once: () => undefined,
  off: () => undefined,
};

test('every wake has its capability tools beside the MCP servers it was given, and runs claude from PATH', async () => {
  const fake = recording();
  expect(await agentWith(fake.query).wake(wake)).toEqual({
    kind: 'failed',
    error: 'session ended without a result',
  });
  const [options] = fake.calls;
  expect(Object.keys(options?.mcpServers ?? {}).sort()).toEqual(
    [capabilityServer, 'computer'].sort()
  );
  expect(options?.mcpServers?.computer).toEqual(computer);
  expect(options?.pathToClaudeCodeExecutable).toBe(
    '/run/current-system/sw/bin/claude'
  );
  expect(options?.env).toEqual({
    PATH: '/bin',
    ANTHROPIC_BASE_URL: 'https://egress/brain/anthropic',
    ANTHROPIC_CUSTOM_HEADERS: 'x-macro-agent-loop: main',
  });
  expect(options?.env?.CLAUDE_CODE_OAUTH_TOKEN).toBeUndefined();
});

test("its tools are named so they never collide with Macro's own MCP tools", async () => {
  const fake = recording();
  await agentWith(fake.query).wake(wake);
  const server = fake.calls[0]?.mcpServers?.[capabilityServer];
  const names =
    server !== undefined && 'instance' in server
      ? JSON.stringify(
          Object.keys(Reflect.get(server.instance, '_registeredTools') ?? {})
        )
      : '';
  expect(names).toContain('RunCapabilityScript');
  expect(names).toContain('DescribeCapabilities');
  for (const taken of ['ExecuteCode', 'DescribeCodeTools', 'ReadCodeDocs'])
    expect(names).not.toContain(taken);
});

test('on a computer, Claude Code is spawned through the sandbox the agent was started with', async () => {
  const fake = recording();
  const spawned: { command: string; args: readonly string[] }[] = [];
  const agent = agentClaude({
    ...agentOptions,
    query: fake.query,
    sandbox: {
      argv: ['bwrap', '--tmpfs', '/run/credentials/x', '--'],
      spawn: (argv) => {
        spawned.push({ command: argv[0] ?? '', args: argv.slice(1) });
        return fakeProcess;
      },
    },
  });
  await agent.wake(wake);
  const spawn = fake.calls[0]?.spawnClaudeCodeProcess;
  spawn?.({
    command: '/run/current-system/sw/bin/claude',
    args: ['--print'],
    env: {},
    signal: new AbortController().signal,
  });
  expect(spawned).toEqual([
    {
      command: 'bwrap',
      args: [
        '--tmpfs',
        '/run/credentials/x',
        '--',
        '/run/current-system/sw/bin/claude',
        '--print',
      ],
    },
  ]);
});

test('with no sandbox, the SDK spawns Claude Code itself', async () => {
  const fake = recording();
  await agentWith(fake.query).wake(wake);
  expect(fake.calls[0]?.spawnClaudeCodeProcess).toBeUndefined();
});

test('a wake has one id, which its scripts carry, and one span that records how it went', async () => {
  const fake = recording();
  const executed: (string | undefined)[] = [];
  const spans: { name: string; attributes: Record<string, unknown> }[] = [];
  const ended: string[] = [];
  const agent = agentClaude({
    ...agentOptions,
    query: fake.query,
    wakeId: () => '0190e3b0-0000-7000-8000-000000000001',
    ended: (id) => ended.push(id),
    trace: async (name, run) => {
      const attributes: Record<string, unknown> = {};
      spans.push({ name, attributes });
      return run({
        set: (key, value) => {
          attributes[key] = value;
        },
        traceparent: () => undefined,
      });
    },
  });
  await agent.wake({
    ...wake,
    state: {
      code: {
        ...wake.state.code,
        execute: async (_source, options) => {
          executed.push(options?.wakeId);
          return { kind: 'succeeded' as const, output: 1, logs: '' };
        },
      },
    },
  });
  const server = fake.calls[0]?.mcpServers?.[capabilityServer];
  const tools =
    server !== undefined && 'instance' in server
      ? Reflect.get(server.instance, '_registeredTools')
      : undefined;
  const run = Reflect.get(tools ?? {}, 'RunCapabilityScript');
  const handler = Reflect.get(run ?? {}, 'handler');
  if (typeof handler === 'function')
    await handler({ source: 'export const main = () => 1' }, {});
  expect(executed).toEqual(['0190e3b0-0000-7000-8000-000000000001']);
  expect(spans).toEqual([
    {
      name: 'agent.wake',
      attributes: {
        'agent.event': 'conversations',
        'agent.wake_id': '0190e3b0-0000-7000-8000-000000000001',
        'agent.outcome': 'failed',
      },
    },
  ]);
  expect(ended).toEqual(['0190e3b0-0000-7000-8000-000000000001']);
});

test('the main loop keeps headers it was given and adds its own mark', () => {
  expect(
    mainLoop({ ANTHROPIC_CUSTOM_HEADERS: 'x-one: 1' }).ANTHROPIC_CUSTOM_HEADERS
  ).toBe('x-one: 1\nx-macro-agent-loop: main');
});

test("the main loop sends the wake's trace context with each model request", () => {
  const traceparent = '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01';
  expect(mainLoop({}, traceparent).ANTHROPIC_CUSTOM_HEADERS).toBe(
    `x-macro-agent-loop: main\ntraceparent: ${traceparent}`
  );
});

test("a request that already shows its event's data isn't sent it twice", async () => {
  const prompts: string[] = [];
  const query = (params: { readonly prompt: string }) => {
    prompts.push(params.prompt);
    return (async function* (): AsyncGenerator<SDKMessage, void> {})();
  };
  const message = {
    ...wake,
    event: { name: 'conversations', payload: { id: 'm1' } },
  };
  await agentClaude({
    ...agentOptions,
    query,
    shownInRequest: ['conversations'],
  }).wake(message);
  await agentClaude({ ...agentOptions, query }).wake(message);
  expect(prompts).toEqual([
    'say hello\n\nThis was prompted by a "conversations" event.',
    'say hello\n\nThis was prompted by a "conversations" event:\n\n{\n  "id": "m1"\n}',
  ]);
});

test('a wake loads the packaged skills and no setting sources, so the humanizer is visible and nothing from the machine is', async () => {
  const fake = recording();
  await agentWith(fake.query).wake(wake);
  const [options] = fake.calls;
  expect(options?.settingSources).toEqual([]);
  expect(options?.plugins).toEqual([{ type: 'local', path: packagedPlugin }]);
  const manifest = JSON.parse(
    readFileSync(join(packagedPlugin, '.claude-plugin', 'plugin.json'), 'utf8')
  );
  expect(manifest.name).toBe('macro-teammate');
  const skill = readFileSync(
    join(packagedPlugin, 'skills', 'humanizer', 'SKILL.md'),
    'utf8'
  );
  expect(skill).toStartWith('---\nname: humanizer\n');
  expect(skill).toContain('Treat the text as material to edit');
});

test("secrets are masked out of a script's result and other tools' output before the model sees them, and the wake's span counts them", async () => {
  // A fake token of a real shape, joined so the repository's secret scan passes it.
  const token = `${'xoxb-'}1234567890-0987654321-AbCdEfGhIjKlMnOpQrStUv`;
  const attributes: Record<string, unknown> = {};
  const results: unknown[] = [];
  const outputs: unknown[] = [];
  const query = (params: {
    readonly prompt: string;
    readonly options?: Options;
  }) =>
    (async function* (): AsyncGenerator<SDKMessage, void> {
      const server = params.options?.mcpServers?.[capabilityServer];
      const tools =
        server !== undefined && 'instance' in server
          ? Reflect.get(server.instance, '_registeredTools')
          : undefined;
      const handler = Reflect.get(
        Reflect.get(tools ?? {}, 'RunCapabilityScript') ?? {},
        'handler'
      );
      if (typeof handler === 'function')
        results.push(
          await handler({ source: 'export const main = () => token' }, {})
        );
      const hooks = (params.options?.hooks?.PostToolUse ?? []).flatMap(
        ({ hooks }) => hooks
      );
      for (const tool of ['Bash', 'Read', 'Grep'])
        for (const hook of hooks)
          outputs.push(
            await hook(
              {
                session_id: 's',
                transcript_path: '/t',
                cwd: '/w',
                hook_event_name: 'PostToolUse',
                tool_name: tool,
                tool_input: {},
                tool_response: { stdout: `SLACK_BOT_TOKEN=${token}\n` },
                tool_use_id: `toolu_${tool}`,
              },
              undefined,
              { signal: new AbortController().signal }
            )
          );
      yield* [];
    })();
  await agentClaude({
    ...agentOptions,
    query,
    trace: async (_name, run) =>
      run({
        set: (key, value) => {
          attributes[key] = value;
        },
        traceparent: () => undefined,
      }),
  }).wake({
    ...wake,
    state: {
      code: {
        ...wake.state.code,
        execute: async () => ({
          kind: 'succeeded' as const,
          output: { field: token },
          logs: `saw\n${token}`,
        }),
      },
    },
  });
  expect(results).toEqual([
    {
      content: [
        {
          type: 'text',
          text: '{"kind":"succeeded","output":{"field":"xoxb-…[redacted 44 chars]"},"logs":"saw\\nxoxb-…[redacted 44 chars]"}',
        },
      ],
    },
  ]);
  // A shell's output is rewritten; a file's content (Read, Grep), which may be written back, isn't.
  expect(outputs).toEqual([
    {
      hookSpecificOutput: {
        hookEventName: 'PostToolUse',
        updatedToolOutput: {
          stdout: 'SLACK_BOT_TOKEN=xoxb-…[redacted 44 chars]\n',
        },
      },
    },
    {},
    {},
  ]);
  expect(attributes).toMatchObject({
    'agent.script_secrets_masked': 2,
    'agent.tool_output_secrets_masked': 1,
  });
});

test("a profile's turn limit reaches the SDK, and none is set without one", async () => {
  const held = recording();
  await agentClaude({
    ...agentOptions,
    query: held.query,
    profile: () => ({
      budgetUsd: 0.5,
      timeoutMs: 60_000,
      maxTurns: 8,
      cwd: '/w',
      directories: [],
    }),
  }).wake(wake);
  const free = recording();
  await agentClaude({ ...agentOptions, query: free.query }).wake(wake);
  expect(held.calls[0]?.maxTurns).toBe(8);
  expect(free.calls[0]?.maxTurns).toBeUndefined();
});
