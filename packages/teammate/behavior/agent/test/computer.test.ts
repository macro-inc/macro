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
  desktopRefusal,
  desktopServer,
  desktopStatus,
  processStops,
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
  driver = async () => 'agent',
  stopped,
}: {
  readonly query: ReturnType<typeof session>;
  readonly trace: Trace;
  readonly guards?: readonly Guard[];
  readonly driver?: () => Promise<ScreenDriver>;
  readonly stopped?: () => number;
}) =>
  agentClaude({
    query,
    trace,
    guards,
    screenDriver: driver,
    ...(stopped === undefined ? {} : { processStopped: stopped }),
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
      'computer.driver_end': 'agent',
      'computer.paused': false,
    },
    {
      'computer.family': 'desktop',
      'computer.action': 'type_text',
      'computer.driver': 'agent',
      'computer.outcome': 'ok',
      'computer.driver_end': 'agent',
      'computer.paused': false,
    },
    {
      'computer.family': 'desktop',
      'computer.action': 'click',
      'computer.driver': 'agent',
      'computer.outcome': 'error',
      'computer.driver_end': 'agent',
      'computer.paused': false,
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

test('while the owner drives the screen, no desktop call runs: each is denied as blocked, and a guard refusal stays its own outcome', async () => {
  const { spans, trace } = recording();
  const denied: string[] = [];
  const noClicks: Guard = {
    name: 'no-clicks',
    check: ({ tool }) =>
      tool === desktopTool('click') ? 'not now' : undefined,
  };
  await agent({
    trace,
    driver: async () => 'owner',
    guards: [noClicks],
    query: session(
      [
        { tool: desktopTool('screenshot'), input: {}, finish: 'ok' },
        { tool: desktopTool('click'), input: { x: 1, y: 1 }, finish: 'ok' },
        { tool: 'Bash', input: { command: 'ls' }, finish: 'ok' },
      ],
      denied
    ),
  }).wake(wake);
  expect(denied).toEqual([desktopTool('screenshot'), desktopTool('click')]);
  expect(
    desktopSpans(spans).map(({ fields }) => [
      fields['computer.action'],
      fields['computer.driver'],
      fields['computer.outcome'],
      fields['computer.driver_end'],
    ])
  ).toEqual([
    ['screenshot', 'owner', 'blocked_owner_control', undefined],
    ['click', 'owner', 'refused', undefined],
  ]);
});

test('while the CAPTCHA solver holds the screen, a desktop call is denied as blocked_solver; other tools still run', async () => {
  const { spans, trace } = recording();
  const denied: string[] = [];
  await agent({
    trace,
    driver: async () => 'solver',
    query: session(
      [
        { tool: desktopTool('press_key'), input: {}, finish: 'ok' },
        { tool: 'Bash', input: { command: 'ls' }, finish: 'ok' },
      ],
      denied
    ),
  }).wake(wake);
  expect(denied).toEqual([desktopTool('press_key')]);
  expect(desktopSpans(spans)[0]?.fields['computer.outcome']).toBe(
    'blocked_solver'
  );
});

test('the refusals say who drives and to look before acting again', () => {
  expect(desktopRefusal('agent')).toBeUndefined();
  expect(desktopRefusal('owner')?.reason).toContain('owner is driving');
  expect(desktopRefusal('solver')?.reason).toContain('solveCaptcha');
  for (const driving of ['owner', 'solver'] as const)
    expect(desktopRefusal(driving)?.reason).toContain('look before acting');
});

test('a call during which a take-over began and ended records both drivers and that it was paused', async () => {
  const { spans, trace } = recording();
  const drivers: ScreenDriver[] = ['agent', 'owner'];
  let stops = 0;
  const actions = desktopActions({
    trace,
    driver: async () => drivers.shift() ?? 'agent',
    stopped: () => stops,
    parent: undefined,
  });
  expect(
    await actions.start('toolu_a', desktopTool('click'), undefined)
  ).toBeUndefined();
  stops += 1;
  actions.finish('toolu_a', 'ok');
  await actions.settle();
  expect(spans[0]?.fields).toMatchObject({
    'computer.driver': 'agent',
    'computer.driver_end': 'owner',
    'computer.paused': true,
    'computer.outcome': 'ok',
  });
});

test('a process stop counts once the loop ticks late, and already while it is still late', () => {
  let now = 0;
  const stops = processStops({ now: () => now, thresholdMs: 5_000 });
  now = 1_000;
  stops.tick();
  expect(stops.stopped()).toBe(0);
  now = 30_000;
  expect(stops.stopped()).toBe(1);
  stops.tick();
  expect(stops.stopped()).toBe(1);
  now = 31_000;
  stops.tick();
  expect(stops.stopped()).toBe(1);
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

test('overlapping calls wait for who drives, then end independently under the wake span', async () => {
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
  const starting = [
    actions.start('toolu_a', desktopTool('screenshot'), undefined),
    actions.start('toolu_b', desktopTool('click'), undefined),
  ];
  // A call waits for who drives before it may run.
  const early = await Promise.race([
    Promise.all(starting),
    (async () => {
      await Bun.sleep(10);
      return 'waiting' as const;
    })(),
  ]);
  expect(early).toBe('waiting');
  driving.resolve('agent');
  expect(await Promise.all(starting)).toEqual([undefined, undefined]);
  actions.finish('toolu_b', 'interrupted');
  actions.finish('toolu_a', 'ok');
  await actions.settle();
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

test('a screen driver that cannot be read refuses the call, fail closed, and records it as unknown', async () => {
  const { spans, trace } = recording();
  const actions = desktopActions({
    trace,
    driver: async () => {
      throw new Error('EACCES');
    },
    parent: undefined,
  });
  expect(
    await actions.start('toolu_a', desktopTool('screenshot'), undefined)
  ).toContain("can't be read");
  await actions.settle();
  expect(spans[0]?.fields['computer.driver']).toBe('unknown');
  expect(spans[0]?.fields['computer.outcome']).toBe('refused');
  expect(JSON.stringify(spans)).not.toContain('EACCES');
});

test('a wake that ends while a call is still reading who drives ends that span as abandoned, and the call never runs', async () => {
  const { spans, trace } = recording();
  const driving = Promise.withResolvers<ScreenDriver>();
  const actions = desktopActions({
    trace,
    driver: () => driving.promise,
    parent: undefined,
  });
  const verdict = actions.start('toolu_a', desktopTool('click'), undefined);
  const settled = actions.settle();
  driving.resolve('agent');
  expect(await verdict).toContain('wake ended');
  await settled;
  expect(spans[0]?.fields['computer.outcome']).toBe('abandoned');
  expect(spans[0]?.fields['computer.driver_end']).toBeUndefined();
});

test('the same call held twice gets one span and the first verdict', async () => {
  const { spans, trace } = recording();
  const actions = desktopActions({
    trace,
    driver: async () => 'owner',
    parent: undefined,
  });
  const verdicts = await Promise.all([
    actions.start('toolu_a', desktopTool('click'), undefined),
    actions.start('toolu_a', desktopTool('click'), undefined),
  ]);
  await actions.settle();
  expect(verdicts[0]).toContain('owner is driving');
  expect(verdicts[1]).toBe(verdicts[0]);
  expect(spans).toHaveLength(1);
});

test('a read of who drives that hangs counts as unknown: the call is refused and its span still ends, so the wake can return', async () => {
  const { spans, trace } = recording();
  const actions = desktopActions({
    trace,
    driver: () => new Promise<ScreenDriver>(() => undefined),
    parent: undefined,
    driverTimeoutMs: 10,
  });
  expect(
    await actions.start('toolu_a', desktopTool('click'), undefined)
  ).toContain("can't be read");
  await actions.settle();
  expect(spans[0]?.fields['computer.driver']).toBe('unknown');
  expect(spans[0]?.fields['computer.outcome']).toBe('refused');
});

test('a call whose ending read of who drives hangs still ends its span, with the driver unknown and the pause taken as it ended', async () => {
  const { spans, trace } = recording();
  let reads = 0;
  let stops = 0;
  const actions = desktopActions({
    trace,
    driver: () => {
      reads += 1;
      return reads === 1
        ? Promise.resolve<ScreenDriver>('agent')
        : new Promise<ScreenDriver>(() => {
            // The ending read never answers; a stop counted during it doesn't belong to the call.
            stops += 1;
          });
    },
    stopped: () => stops,
    parent: undefined,
    driverTimeoutMs: 10,
  });
  expect(
    await actions.start('toolu_a', desktopTool('click'), undefined)
  ).toBeUndefined();
  actions.finish('toolu_a', 'ok');
  await actions.settle();
  expect(spans[0]?.fields).toMatchObject({
    'computer.outcome': 'ok',
    'computer.paused': false,
    'computer.driver_end': 'unknown',
  });
});

test('any other tool passes its guard verdict through without a span or a driver read', async () => {
  const { spans, trace } = recording();
  let reads = 0;
  const actions = desktopActions({
    trace,
    driver: async () => {
      reads += 1;
      return 'owner';
    },
    parent: undefined,
  });
  expect(await actions.start('toolu_a', 'Bash', undefined)).toBeUndefined();
  expect(await actions.start('toolu_b', 'Bash', 'no')).toBe('no');
  await actions.settle();
  expect(reads).toBe(0);
  expect(spans).toEqual([]);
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
    screenDriver: async () => 'agent',
    wakeId: () => '0190e3b0-0000-7000-8000-000000000003',
    notes: async (id) => {
      shown.push(id);
      return shown.length === 1 ? 'Note n1 (message): stop' : undefined;
    },
    running: {
      started: async ({ event }, id) => {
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
    screenDriver: async () => 'agent',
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
    screenDriver: async () => 'agent',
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

test('only a call refused because the owner drives is reported as refused, not one that ran while a take-over began', async () => {
  const { trace } = recording();
  let refused = 0;
  let driver: ScreenDriver = 'agent';
  const actions = desktopActions({
    trace,
    driver: async () => driver,
    ownerRefused: async () => {
      refused += 1;
    },
    parent: undefined,
  });
  expect(await actions.start('toolu_a', desktopTool('click'), undefined)).toBe(
    undefined
  );
  // A take-over begins while the call runs: its end reads the owner.
  driver = 'owner';
  actions.finish('toolu_a', 'ok');
  expect(refused).toBe(0);
  expect(
    await actions.start('toolu_b', desktopTool('click'), undefined)
  ).toBeDefined();
  await actions.settle();
  expect(refused).toBe(1);
});
