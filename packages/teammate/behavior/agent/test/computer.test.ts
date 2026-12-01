import { expect, test } from 'bun:test';
import type {
  HookCallback,
  HookEvent,
  Options,
  SDKMessage,
} from '@anthropic-ai/claude-agent-sdk';
import type { Trace } from '../claude.ts';
import { agentClaude } from '../claude.ts';
import {
  desktopAction,
  desktopActions,
  desktopServer,
  desktopStatus,
  type ScreenDriver,
} from '../computer.ts';
import type { Guard } from '../guard.ts';

/** A trace that keeps each span's name, fields and failure category. */
const recording = () => {
  const spans: {
    name: string;
    fields: Record<string, unknown>;
    failed?: string;
  }[] = [];
  const trace: Trace = (name, run) => {
    const span: (typeof spans)[number] = { name, fields: {} };
    spans.push(span);
    return run({
      set: (key, value) => {
        span.fields[key] = value;
      },
      traceparent: () => undefined,
      fail: (category) => {
        span.failed = category;
      },
    });
  };
  return { spans, trace };
};

const base = {
  session_id: 's',
  transcript_path: '/t',
  cwd: '/w',
};

const signal = { signal: new AbortController().signal };

/** The hooks a wake gave its session, by event. */
const hooksOf = (options: Options | undefined, event: HookEvent) =>
  (options?.hooks?.[event] ?? []).flatMap(({ hooks }) => hooks);

const call = async (
  hooks: readonly HookCallback[],
  input: Parameters<HookCallback>[0]
) => {
  const outputs = [];
  for (const hook of hooks) outputs.push(await hook(input, undefined, signal));
  return outputs;
};

const desktopTool = (action: string) => `mcp__${desktopServer}__${action}`;

/**
 * A session that makes the given tool calls through the wake's hooks, as
 * Claude Code would, then ends without a result: `finish` says how each one
 * ends (`ok`, `failure`, or `none` for a call that never reports back).
 */
const session =
  (
    calls: readonly {
      readonly tool: string;
      readonly input: unknown;
      readonly finish: 'ok' | 'error result' | 'failure' | 'interrupt' | 'none';
    }[],
    denied: string[]
  ) =>
  (params: { readonly prompt: string; readonly options?: Options }) =>
    (async function* (): AsyncGenerator<SDKMessage, void> {
      for (const [index, { tool, input, finish }] of calls.entries()) {
        const id = `toolu_${index}`;
        const [decision] = await call(hooksOf(params.options, 'PreToolUse'), {
          ...base,
          hook_event_name: 'PreToolUse',
          tool_name: tool,
          tool_input: input,
          tool_use_id: id,
        });
        if (
          decision !== undefined &&
          'hookSpecificOutput' in decision &&
          decision.hookSpecificOutput?.hookEventName === 'PreToolUse' &&
          decision.hookSpecificOutput.permissionDecision === 'deny'
        ) {
          denied.push(tool);
          continue;
        }
        if (finish === 'ok' || finish === 'error result')
          await call(hooksOf(params.options, 'PostToolUse'), {
            ...base,
            hook_event_name: 'PostToolUse',
            tool_name: tool,
            tool_input: input,
            tool_response:
              finish === 'ok'
                ? { content: [] }
                : { content: [], isError: true },
            tool_use_id: id,
          });
        if (finish === 'failure' || finish === 'interrupt')
          await call(hooksOf(params.options, 'PostToolUseFailure'), {
            ...base,
            hook_event_name: 'PostToolUseFailure',
            tool_name: tool,
            tool_input: input,
            tool_use_id: id,
            error: 'X11 connection refused to :1',
            is_interrupt: finish === 'interrupt',
          });
      }
      // It never produces a message: the wake ends without a result.
      yield* [];
    })();

const wake = {
  request: 'do it',
  systemPrompt: 'You are an agent.',
  event: { name: 'later', payload: {} },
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

const agent = ({
  query,
  trace,
  guards = [],
  driver = 'agent',
}: {
  readonly query: ReturnType<typeof session>;
  readonly trace: Trace;
  readonly guards?: readonly Guard[];
  readonly driver?: ScreenDriver;
}) =>
  agentClaude({
    query,
    trace,
    guards,
    screenDriver: async () => driver,
    claude: () => 'claude',
    mcpServers: {},
    model: 'claude-test',
    profile: () => ({
      budgetUsd: 1,
      timeoutMs: 60_000,
      cwd: '/w',
      directories: [],
    }),
    environment: async () => ({}),
    after: () => () => undefined,
    record: async () => undefined,
    wakeId: () => '0190e3b0-0000-7000-8000-00000000000f',
    notes: async () => undefined,
    running: { started: async () => {}, ended: async () => {} },
  });

const desktopSpans = (spans: ReturnType<typeof recording>['spans']) =>
  spans.filter(({ name }) => name === 'desktop.action');

test('a native-app target goes through the desktop server: each call is a desktop span with its action and outcome, never its input', async () => {
  const { spans, trace } = recording();
  await agent({
    trace,
    query: session(
      [
        { tool: desktopTool('screenshot'), input: {}, finish: 'ok' },
        {
          tool: desktopTool('type_text'),
          input: { text: 'quarterly numbers', window: 'LibreOffice Calc' },
          finish: 'ok',
        },
        {
          tool: desktopTool('click'),
          input: { x: 412, y: 88 },
          finish: 'error result',
        },
      ],
      []
    ),
  }).wake(wake);
  expect(desktopSpans(spans).map(({ fields }) => fields)).toEqual([
    {
      'computer.family': 'desktop',
      'computer.action': 'screenshot',
      'computer.driver': 'agent',
      'computer.outcome': 'ok',
    },
    {
      'computer.family': 'desktop',
      'computer.action': 'type_text',
      'computer.driver': 'agent',
      'computer.outcome': 'ok',
    },
    {
      'computer.family': 'desktop',
      'computer.action': 'click',
      'computer.driver': 'agent',
      'computer.outcome': 'error',
    },
  ]);
  expect(desktopSpans(spans)[2]?.failed).toBe('desktop_action_failed');
  const recorded = JSON.stringify(spans);
  for (const secret of ['quarterly numbers', 'LibreOffice', '412'])
    expect(recorded).not.toContain(secret);
});

test('a web target through the browser capability makes no desktop span: its steps are traced by the browser area', async () => {
  const { spans, trace } = recording();
  await agent({
    trace,
    query: session(
      [
        {
          tool: 'mcp__agent__RunCapabilityScript',
          input: { source: 'openPage("https://example.com/")' },
          finish: 'ok',
        },
        { tool: 'Bash', input: { command: 'ls' }, finish: 'ok' },
      ],
      []
    ),
  }).wake(wake);
  expect(desktopSpans(spans)).toEqual([]);
  expect(JSON.stringify(spans)).not.toContain('example.com');
});

test('a desktop server that is down: the failed call is an error span, without the error text', async () => {
  const { spans, trace } = recording();
  await agent({
    trace,
    query: session(
      [
        { tool: desktopTool('screenshot'), input: {}, finish: 'failure' },
        { tool: desktopTool('key'), input: {}, finish: 'interrupt' },
      ],
      []
    ),
  }).wake(wake);
  expect(desktopSpans(spans)[0]?.fields['computer.outcome']).toBe('error');
  expect(desktopSpans(spans)[1]?.fields['computer.outcome']).toBe(
    'interrupted'
  );
  expect(JSON.stringify(spans)).not.toContain('X11');
});

test('while the owner drives the screen, a desktop call records who drove, and a guard refusal is its own outcome', async () => {
  const { spans, trace } = recording();
  const denied: string[] = [];
  const noClicks: Guard = {
    name: 'no-clicks',
    check: ({ tool }) =>
      tool === desktopTool('click') ? 'not now' : undefined,
  };
  await agent({
    trace,
    driver: 'owner',
    guards: [noClicks],
    query: session(
      [
        { tool: desktopTool('screenshot'), input: {}, finish: 'ok' },
        { tool: desktopTool('click'), input: { x: 1, y: 1 }, finish: 'ok' },
      ],
      denied
    ),
  }).wake(wake);
  expect(denied).toEqual([desktopTool('click')]);
  expect(
    desktopSpans(spans).map(({ fields }) => [
      fields['computer.action'],
      fields['computer.driver'],
      fields['computer.outcome'],
    ])
  ).toEqual([
    ['screenshot', 'owner', 'ok'],
    ['click', 'owner', 'refused'],
  ]);
});

test('a call that never reports back is ended as abandoned when the wake ends', async () => {
  const { spans, trace } = recording();
  await agent({
    trace,
    query: session(
      [{ tool: desktopTool('wait'), input: {}, finish: 'none' }],
      []
    ),
  }).wake(wake);
  expect(desktopSpans(spans)[0]?.fields['computer.outcome']).toBe('abandoned');
});

test('desktop actions are only the desktop server’s tools', () => {
  expect(desktopAction(desktopTool('key'))).toBe('key');
  expect(desktopAction(`mcp__${desktopServer}__`)).toBeUndefined();
  expect(desktopAction('mcp__agent__RunCapabilityScript')).toBeUndefined();
  expect(desktopAction(`mcp__other-${desktopServer}__click`)).toBeUndefined();
});

test("the desktop server's availability is its MCP status, or absent", () => {
  expect(
    desktopStatus([
      { name: 'agent', status: 'connected' },
      { name: desktopServer, status: 'failed' },
    ])
  ).toBe('failed');
  expect(desktopStatus([{ name: desktopServer, status: 'connected' }])).toBe(
    'connected'
  );
  expect(desktopStatus([{ name: 'agent', status: 'connected' }])).toBe(
    'absent'
  );
});

test('overlapping calls end independently, under the wake span, and settle waits for a span still reading who drives', async () => {
  const parents: (string | undefined)[] = [];
  const { spans, trace: record } = recording();
  const trace: Trace = (name, run, parent) => {
    parents.push(parent);
    return record(name, run, parent);
  };
  const driving = Promise.withResolvers<ScreenDriver>();
  const actions = desktopActions({
    trace,
    driver: () => driving.promise,
    parent: '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01',
  });
  actions.start('toolu_a', desktopTool('screenshot'));
  actions.start('toolu_b', desktopTool('click'));
  actions.finish('toolu_b', 'interrupted');
  actions.finish('toolu_a', 'ok');
  let settled = false;
  const settling = actions.settle().then(() => {
    settled = true;
  });
  await Promise.resolve();
  expect(settled).toBe(false);
  driving.resolve('agent');
  await settling;
  expect(
    spans.map(({ fields }) => [
      fields['computer.action'],
      fields['computer.outcome'],
    ])
  ).toEqual([
    ['screenshot', 'ok'],
    ['click', 'interrupted'],
  ]);
  expect(parents).toEqual([
    '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01',
    '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01',
  ]);
});

test('a screen driver that cannot be read is unknown, and the action is still recorded', async () => {
  const { spans, trace } = recording();
  const actions = desktopActions({
    trace,
    driver: async () => {
      throw new Error('EACCES');
    },
    parent: undefined,
  });
  actions.start('toolu_a', desktopTool('screenshot'));
  actions.finish('toolu_a', 'ok');
  await actions.settle();
  expect(spans[0]?.fields['computer.driver']).toBe('unknown');
  expect(spans[0]?.fields['computer.outcome']).toBe('ok');
});

test('a wake is shown its notes after a tool call, and is on record while it runs', async () => {
  const shown: string[] = [];
  const outputs: unknown[] = [];
  const lifecycle: string[] = [];
  const agent = agentClaude({
    claude: () => 'claude',
    mcpServers: {},
    model: 'claude-test',
    profile: () => ({
      budgetUsd: 1,
      timeoutMs: 60_000,
      cwd: '/w',
      directories: [],
    }),
    environment: async () => ({}),
    after: () => () => undefined,
    guards: [],
    record: async () => undefined,
    wakeId: () => '0190e3b0-0000-7000-8000-000000000003',
    notes: async (id) => {
      shown.push(id);
      return shown.length === 1 ? 'Note n1 (message): stop' : undefined;
    },
    running: {
      started: async (event, id) => {
        lifecycle.push(`started ${event.name} ${id}`);
      },
      ended: async (id) => {
        lifecycle.push(`ended ${id}`);
      },
    },
    query: (params) =>
      (async function* (): AsyncGenerator<SDKMessage, void> {
        for (const [index, event] of (
          ['PostToolUse', 'PostToolUseFailure'] as const
        ).entries())
          outputs.push(
            ...(await call(
              hooksOf(params.options, event),
              event === 'PostToolUse'
                ? {
                    ...base,
                    hook_event_name: event,
                    tool_name: 'Bash',
                    tool_input: {},
                    tool_response: { content: [] },
                    tool_use_id: `toolu_${index}`,
                  }
                : {
                    ...base,
                    hook_event_name: event,
                    tool_name: 'Bash',
                    tool_input: {},
                    tool_use_id: `toolu_${index}`,
                    error: 'boom',
                  }
            ))
          );
        yield* [];
      })(),
  });
  await agent.wake(wake);
  expect(outputs).toEqual([
    {
      hookSpecificOutput: {
        hookEventName: 'PostToolUse',
        additionalContext: 'Note n1 (message): stop',
      },
    },
    {},
  ]);
  expect(lifecycle).toEqual([
    'started later 0190e3b0-0000-7000-8000-000000000003',
    'ended 0190e3b0-0000-7000-8000-000000000003',
  ]);
});

test('notes that cannot be read never fail the tool call', async () => {
  const outputs: unknown[] = [];
  const agent = agentClaude({
    claude: () => 'claude',
    mcpServers: {},
    model: 'claude-test',
    profile: () => ({
      budgetUsd: 1,
      timeoutMs: 60_000,
      cwd: '/w',
      directories: [],
    }),
    environment: async () => ({}),
    after: () => () => undefined,
    guards: [],
    record: async () => undefined,
    wakeId: () => '0190e3b0-0000-7000-8000-000000000004',
    notes: async () => {
      throw new Error('disk gone');
    },
    running: { started: async () => {}, ended: async () => {} },
    query: (params) =>
      (async function* (): AsyncGenerator<SDKMessage, void> {
        outputs.push(
          ...(await call(hooksOf(params.options, 'PostToolUse'), {
            ...base,
            hook_event_name: 'PostToolUse',
            tool_name: 'Bash',
            tool_input: {},
            tool_response: { content: [] },
            tool_use_id: 'toolu_0',
          }))
        );
        yield* [];
      })(),
  });
  await agent.wake(wake);
  expect(outputs).toEqual([{}]);
});

test("a subagent's tool call never takes the run's notes", async () => {
  const outputs: unknown[] = [];
  let asked = 0;
  const agent = agentClaude({
    claude: () => 'claude',
    mcpServers: {},
    model: 'claude-test',
    profile: () => ({
      budgetUsd: 1,
      timeoutMs: 60_000,
      cwd: '/w',
      directories: [],
    }),
    environment: async () => ({}),
    after: () => () => undefined,
    guards: [],
    record: async () => undefined,
    wakeId: () => '0190e3b0-0000-7000-8000-000000000005',
    notes: async () => {
      asked += 1;
      return 'Note n1 (message): stop';
    },
    running: { started: async () => {}, ended: async () => {} },
    query: (params) =>
      (async function* (): AsyncGenerator<SDKMessage, void> {
        outputs.push(
          ...(await call(hooksOf(params.options, 'PostToolUse'), {
            ...base,
            agent_id: 'subagent-1',
            hook_event_name: 'PostToolUse',
            tool_name: 'Bash',
            tool_input: {},
            tool_response: { content: [] },
            tool_use_id: 'toolu_0',
          }))
        );
        yield* [];
      })(),
  });
  await agent.wake(wake);
  expect(outputs).toEqual([{}]);
  expect(asked).toBe(0);
});
