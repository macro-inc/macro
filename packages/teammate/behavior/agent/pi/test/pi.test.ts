/**
 * The Pi brain end to end, with Pi's own fake provider in place of a model:
 * the real session, the real tool host, the real session file. Nothing
 * reaches a network.
 */
import 'temporal-polyfill/global';
import { afterEach, beforeEach, expect, test } from 'bun:test';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  watch,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import type { ToolResultMessage } from '@earendil-works/pi-ai';
import {
  fauxAssistantMessage,
  fauxProvider,
  fauxToolCall,
} from '@earendil-works/pi-ai/providers/faux';
import { OwnerTimeZoneUnavailable } from '../../../context/owner-time-zone.ts';
import { emptyRuntime, piSessions } from '../../../context/pi.ts';
import { sessionFiles } from '../../../context/sessions.ts';
import { startToolHost } from '../../../context/tool-host/index.ts';
import { wakeHeader } from '../../../context/wake-header.ts';
import { outOfCredits } from '../../billing.ts';
import { showImage } from '../../content.ts';
import type { Guard } from '../../guard.ts';
import { passthrough, type Trace } from '../../trace.ts';
import {
  cancelledWake,
  spannedWakes,
  type WakeStops,
  wakeStops,
} from '../../wake.ts';
import { currentWake } from '../../wakes.ts';
import { agentPi, wakeEntry } from '../index.ts';

const wakeId = '0190e3b0-0000-7000-8000-0000000000c1';
const systemPrompt = 'You are a teammate. This is the whole system prompt.';

let root = '';
beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'pi-brain-'));
});
afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

const wake = (
  execute: (
    source: string,
    wake: string | undefined
  ) => Promise<unknown> = async () => 1
) => ({
  request: 'say hello',
  systemPrompt,
  event: { name: 'conversations', payload: { channelId: 'c1' } },
  state: {
    code: {
      catalog: '',
      script: { file: '/w/behavior/index.ts', name: 'Script' },
      describe: async (names: readonly string[]) => `docs of ${names.join()}`,
      execute: async (
        source: string,
        options?: { readonly wakeId?: string }
      ) => ({
        kind: 'succeeded' as const,
        output: await execute(source, options?.wakeId),
        logs: '',
      }),
    },
  },
});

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

const rig = async ({
  budgetUsd = 5,
  maxTurns,
  guards = [],
  costPerAnswer = 0,
  after = () => () => undefined,
  skills = [],
  job,
  notes = async () => undefined,
  now = () => Temporal.Instant.from('2026-12-03T17:04:00Z'),
  ownerZone = async () => undefined,
  stops,
  calledOff,
}: {
  readonly budgetUsd?: number;
  readonly maxTurns?: number;
  readonly guards?: readonly Guard[];
  /** What each of the model's answers costs, in USD. */
  readonly costPerAnswer?: number;
  readonly after?: (milliseconds: number, run: () => void) => () => void;
  /** Skill directories each session lists. */
  readonly skills?: readonly string[];
  /** Run every wake in this job's session instead of its own. */
  readonly job?: string;
  /** The wake's notes (the steer area's), asked after each tool call. */
  readonly notes?: (wakeId: string) => Promise<string | undefined>;
  /** The clock and the owner's zone every session's `<current_time>` reads. */
  readonly now?: () => Temporal.Instant;
  readonly ownerZone?: () => Promise<string | undefined>;
  /** Where each wake registers its stop. */
  readonly stops?: WakeStops;
  /** Whether a wake's job was called off already. */
  readonly calledOff?: (wake: { readonly request: string }) => Promise<boolean>;
} = {}) => {
  const runtime = await emptyRuntime();
  const faux = fauxProvider({
    provider: 'anthropic',
    models: [
      { id: 'claude-test', reasoning: true },
      { id: 'claude-deep', reasoning: true },
    ],
  });
  runtime.registerNativeProvider(faux.provider);
  const recorded: object[] = [];
  const settled: string[] = [];
  const { spans, trace } = recording();
  const sessions = sessionFiles({
    directory: join(root, 'sessions'),
    cwd: root,
    join,
    now: () => Temporal.Now.instant().toString(),
  });
  const open = piSessions({
    runtime: async () => runtime,
    agentDirectory: join(root, 'pi'),
    skills,
    time: { now, ownerZone, askOwner: true },
  });
  const sentHeaders: Record<string, string | null>[] = [];
  const told: string[] = [];
  const finished: string[] = [];
  // Each wake as it starts and ends, as the steer area is told.
  const lifecycle: string[] = [];
  const agent = agentPi({
    roles: {
      brain: {
        model: { provider: 'anthropic', id: 'claude-test' },
        thinking: 'low',
      },
      deep: {
        model: { provider: 'anthropic', id: 'claude-deep' },
        thinking: 'high',
      },
    },
    screenDriver: async () => 'agent',
    // Pi's fake provider reports no cost, so each of its answers is given one first.
    openSession: (options) =>
      open({
        ...options,
        hooks: (pi) => {
          pi.on('message_end', ({ message }) =>
            message.role === 'assistant'
              ? {
                  message: {
                    ...message,
                    usage: {
                      ...message.usage,
                      cost: { ...message.usage.cost, total: costPerAnswer },
                    },
                  },
                }
              : undefined
          );
          options.hooks(pi);
          pi.on('before_provider_headers', ({ headers }) => {
            sentHeaders.push({ ...headers });
          });
        },
      }),
    sessions,
    toolHost: (environment) => startToolHost({ sandbox: [], environment }),
    profile: () => ({
      budgetUsd,
      timeoutMs: 60_000,
      cwd: root,
      directories: [],
      ...(maxTurns === undefined ? {} : { maxTurns }),
    }),
    environment: async () => ({ PATH: process.env.PATH, GH_TOKEN: undefined }),
    after,
    ...(job === undefined
      ? {}
      : { thread: () => ({ kind: 'job' as const, id: job }) }),
    ended: async (run) => {
      settled.push(`${run.session.kind}/${run.session.id} ${run.outcome}`);
    },
    clock: { now: () => Temporal.Now.instant() },
    guards,
    record: async (entry) => {
      recorded.push(entry);
    },
    wakeId: () => wakeId,
    billing: {
      finish: async (id) => {
        finished.push(id);
      },
    },
    trace,
    notes,
    ...(stops === undefined ? {} : { stops }),
    ...(calledOff === undefined ? {} : { calledOff }),
    running: {
      started: async ({ event }, id) => {
        lifecycle.push(`started ${event.name} ${id}`);
      },
      ended: async (id) => {
        lifecycle.push(`ended ${id}`);
      },
    },
    status: {
      started: (id, event) => {
        told.push(`started ${event.name} ${id}`);
      },
      tool: (id, tool, input) => {
        told.push(`tool ${id} ${tool} ${JSON.stringify(input)}`);
      },
      ended: (id) => {
        told.push(`ended ${id}`);
      },
    },
  });
  return {
    agent,
    lifecycle,
    told,
    faux,
    finished,
    recorded,
    spans,
    sentHeaders,
    settled,
    sessions,
    file: sessions.file('wake', wakeId),
  };
};

/** A file's text once something has written a line to it, watched rather than polled. */
const written = (path: string): Promise<string> =>
  new Promise((resolve) => {
    const check = () => {
      const text = existsSync(path) ? readFileSync(path, 'utf8') : '';
      if (!text.endsWith('\n')) return false;
      watcher.close();
      resolve(text.trim());
      return true;
    };
    const watcher = watch(root, check);
    check();
  });

const toolResult = (
  messages: readonly { readonly role: string }[]
): ToolResultMessage | undefined =>
  messages.findLast(
    (message): message is ToolResultMessage => message.role === 'toolResult'
  );

const text = (message: ToolResultMessage | undefined): string =>
  (message?.content ?? [])
    .flatMap((block) => (block.type === 'text' ? [block.text] : []))
    .join('');

test('the model reasons at the level the wake is given', async () => {
  const { agent, faux } = await rig();
  let reasoning: string | undefined;
  faux.setResponses([
    (_context, options) => {
      reasoning = options?.reasoning;
      return fauxAssistantMessage('hello');
    },
  ]);
  expect(await agent.wake(wake())).toEqual({ kind: 'done', reply: 'hello' });
  expect(reasoning).toBe('low');
});

test("a job's run goes to the deep role once its earlier runs failed, and not before", async () => {
  const job = '0190e3b0-0000-7000-8000-0000000000f2';
  const { agent, faux, sessions, spans } = await rig({ job });
  const seen: { model: string; reasoning?: string }[] = [];
  // Two runs that started and never ended: cut off, or thrown.
  const manager = sessions.open('job', job);
  manager.appendCustomEntry(wakeEntry, { run: 1 });
  manager.appendCustomEntry(wakeEntry, { run: 2 });
  sessions.release('job', job);
  faux.setResponses([
    (_context, options, _state, model) => {
      seen.push({ model: model.id, reasoning: options?.reasoning });
      return fauxAssistantMessage('done');
    },
  ]);
  await agent.wake(wake());
  expect(seen).toEqual([{ model: 'claude-deep', reasoning: 'high' }]);
  expect(spans.find(({ name }) => name === 'agent.wake')?.fields).toMatchObject(
    {
      'agent.role': 'deep',
      'agent.model': 'anthropic/claude-deep',
      'agent.thinking': 'high',
    }
  );
});

test('a job with one failed run stays on the brain', async () => {
  const job = '0190e3b0-0000-7000-8000-0000000000f3';
  const { agent, faux, sessions } = await rig({ job });
  const seen: string[] = [];
  const manager = sessions.open('job', job);
  manager.appendCustomEntry(wakeEntry, { run: 1 });
  sessions.release('job', job);
  faux.setResponses([
    (_context, _options, _state, model) => {
      seen.push(model.id);
      return fauxAssistantMessage('done');
    },
  ]);
  await agent.wake(wake());
  expect(seen).toEqual(['claude-test']);
});

test("the model gets the composer's system prompt, the wake's prompt and its tools, and the reply comes back", async () => {
  const { agent, faux, recorded, spans, file } = await rig();
  let seen: { system?: string; tools?: readonly string[]; user?: string } = {};
  faux.setResponses([
    (context) => {
      const system = context.messages.find(
        (message) => message.role === 'system'
      );
      const user = context.messages.find((message) => message.role === 'user');
      seen = {
        system:
          system?.role === 'system'
            ? (system.sections?.preamble ?? undefined)
            : undefined,
        tools:
          system?.role === 'system'
            ? (system.toolsAdded ?? []).map(({ name }) => name)
            : undefined,
        user:
          user?.role === 'user' && Array.isArray(user.content)
            ? user.content
                .flatMap((block) => (block.type === 'text' ? [block.text] : []))
                .join('')
            : undefined,
      };
      return fauxAssistantMessage('hello');
    },
  ]);
  expect(await agent.wake(wake())).toEqual({ kind: 'done', reply: 'hello' });
  expect(seen.system).toBe(systemPrompt);
  expect(seen.tools).toEqual([
    'RunCapabilityScript',
    'DescribeCapabilities',
    'bash',
    'read',
    'write',
    'edit',
  ]);
  expect(seen.user).toStartWith(
    'say hello\n\nThis was prompted by a "conversations" event:'
  );
  expect(recorded).toEqual([
    { event: 'conversations', phase: 'start', session_id: wakeId },
    expect.objectContaining({
      event: 'conversations',
      session_id: wakeId,
      result: 'success',
      cost_usd: 0,
      turns: 1,
    }),
  ]);
  const header = JSON.parse(readFileSync(file, 'utf8').split('\n')[0] ?? '');
  expect(header).toMatchObject({ type: 'session', id: wakeId });
  expect(spans.map(({ name }) => name)).toEqual([
    'agent.wake',
    'chat anthropic/claude-test',
  ]);
  expect(spans[0]?.fields).toMatchObject({
    'agent.brain': 'pi',
    'agent.model': 'anthropic/claude-test',
    'agent.thinking': 'low',
    'agent.outcome': 'done',
    'agent.turns': 1,
    'agent.cost_usd': 0,
  });
  for (const field of [
    'agent.tokens.input',
    'agent.tokens.cached',
    'agent.tokens.cache_write',
    'agent.tokens.output',
  ])
    expect(typeof spans[0]?.fields[field]).toBe('number');
});

test('a wake sees the skills it is given, by name, description and file', async () => {
  const skills = join(root, 'skills');
  const skillFile = join(skills, 'plain-words', 'SKILL.md');
  mkdirSync(dirname(skillFile), { recursive: true });
  writeFileSync(
    skillFile,
    [
      '---',
      'name: plain-words',
      'description: Rewrite text so it reads as a person wrote it.',
      '---',
      '',
      'Use short words.',
    ].join('\n')
  );
  const { agent, faux } = await rig({ skills: [skills] });
  let listed: string | undefined;
  faux.setResponses([
    (context) => {
      const system = context.messages.find(
        (message) => message.role === 'system'
      );
      listed =
        system?.role === 'system'
          ? (system.sections?.skills ?? undefined)
          : undefined;
      return fauxAssistantMessage('ok');
    },
  ]);
  expect(await agent.wake(wake())).toEqual({ kind: 'done', reply: 'ok' });
  expect(listed).toContain('<name>plain-words</name>');
  expect(listed).toContain('Rewrite text so it reads as a person wrote it.');
  expect(listed).toContain(skillFile);
});

test('a wake fails loudly when a skill directory it is given is missing', async () => {
  const { agent, faux } = await rig({ skills: [join(root, 'no-skills')] });
  faux.setResponses([fauxAssistantMessage('never')]);
  await expect(agent.wake(wake())).rejects.toThrow('skills_missing');
});

test('a script runs in the parent with the wake id', async () => {
  const { agent, faux } = await rig();
  const ran: { id: string | undefined; active: string | undefined }[] = [];
  faux.setResponses([
    fauxAssistantMessage(
      fauxToolCall('RunCapabilityScript', {
        source: 'export const main = () => 1',
      }),
      { stopReason: 'toolUse' }
    ),
    (context) =>
      fauxAssistantMessage(`got ${text(toolResult(context.messages))}`),
  ]);
  const woke = await agent.wake(
    wake(async (_source, id) => {
      ran.push({ id, active: currentWake() });
      return 42;
    })
  );
  expect(ran).toEqual([{ id: wakeId, active: wakeId }]);
  expect(currentWake()).toBeUndefined();
  expect(woke).toEqual({
    kind: 'done',
    reply: 'got {"kind":"succeeded","output":42,"logs":""}',
  });
});

test("an image a script shows reaches the model as the tool result's image content", async () => {
  const { agent, faux } = await rig();
  const png = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1]);
  let seen: ToolResultMessage | undefined;
  faux.setResponses([
    fauxAssistantMessage(
      fauxToolCall('RunCapabilityScript', {
        source: 'export const main = () => image',
      }),
      { stopReason: 'toolUse' }
    ),
    (context) => {
      seen = toolResult(context.messages);
      return fauxAssistantMessage('looked');
    },
  ]);
  expect(
    await agent.wake(wake(async () => showImage('image/png', png)))
  ).toEqual({ kind: 'done', reply: 'looked' });
  expect(seen?.isError).toBe(false);
  expect(seen?.content).toEqual([
    {
      type: 'text',
      text: '{"kind":"succeeded","output":{"image":1},"logs":""}',
    },
    { type: 'image', data: png.toString('base64'), mimeType: 'image/png' },
  ]);
});

test('bash runs in the tool host, in the wake directory', async () => {
  const { agent, faux, spans } = await rig();
  faux.setResponses([
    fauxAssistantMessage(
      fauxToolCall('bash', { command: 'echo made > marker; pwd' }),
      {
        stopReason: 'toolUse',
      }
    ),
    (context) =>
      fauxAssistantMessage(text(toolResult(context.messages)).trim()),
  ]);
  expect(await agent.wake(wake())).toEqual({ kind: 'done', reply: root });
  expect(readFileSync(join(root, 'marker'), 'utf8')).toBe('made\n');
  expect(
    spans.find(({ name }) => name === 'execute_tool bash')?.fields
  ).toMatchObject({
    'gen_ai.tool.name': 'bash',
    'agent.tool.outcome': 'ok',
  });
});

test('the status line is told when a wake starts and ends, and each call the guards let through, by the name the model called it', async () => {
  const { agent, faux, told } = await rig({
    guards: [
      {
        name: 'no-reading',
        check: ({ tool }) => (tool === 'read' ? 'no reading' : undefined),
      },
    ],
  });
  faux.setResponses([
    fauxAssistantMessage(fauxToolCall('bash', { command: 'echo one' }), {
      stopReason: 'toolUse',
    }),
    fauxAssistantMessage(fauxToolCall('read', { path: 'notes.txt' }), {
      stopReason: 'toolUse',
    }),
    fauxAssistantMessage('done'),
  ]);
  await agent.wake(wake());
  expect(told).toEqual([
    `started conversations ${wakeId}`,
    `tool ${wakeId} bash {"command":"echo one"}`,
    `ended ${wakeId}`,
  ]);
});

test("a secret a shell prints reaches the model masked, a file's content doesn't, and the wake's span counts them", async () => {
  const token = `${'xoxb-'}1234567890-0987654321-AbCdEfGhIjKlMnOpQrStUv`;
  writeFileSync(join(root, 'notes.txt'), token);
  const { agent, faux, spans } = await rig();
  const seen: string[] = [];
  faux.setResponses([
    fauxAssistantMessage(fauxToolCall('bash', { command: `echo ${token}` }), {
      stopReason: 'toolUse',
    }),
    (context) => {
      seen.push(text(toolResult(context.messages)));
      return fauxAssistantMessage(fauxToolCall('read', { path: 'notes.txt' }), {
        stopReason: 'toolUse',
      });
    },
    (context) => {
      seen.push(text(toolResult(context.messages)));
      return fauxAssistantMessage('done');
    },
  ]);
  await agent.wake(wake());
  expect(seen[0]).not.toContain(token);
  expect(seen[0]).toContain('xoxb-');
  expect(seen[1]).toContain(token);
  expect(spans.find(({ name }) => name === 'agent.wake')?.fields).toMatchObject(
    {
      'agent.tool_output_secrets_masked': 1,
    }
  );
});

test('a wake is shown its notes with the result of its next tool call, once, and is on record while it runs', async () => {
  let asked = 0;
  const { agent, faux, lifecycle } = await rig({
    notes: async (id) => {
      asked += 1;
      return asked === 1 ? `Note n1 (message, for ${id}): stop` : undefined;
    },
  });
  const seen: string[] = [];
  faux.setResponses([
    fauxAssistantMessage(fauxToolCall('bash', { command: 'echo one' }), {
      stopReason: 'toolUse',
    }),
    (context) => {
      seen.push(text(toolResult(context.messages)));
      return fauxAssistantMessage(
        fauxToolCall('bash', { command: 'echo two' }),
        { stopReason: 'toolUse' }
      );
    },
    (context) => {
      seen.push(text(toolResult(context.messages)));
      return fauxAssistantMessage('done');
    },
  ]);
  await agent.wake(wake());
  expect(seen[0]).toContain('one');
  expect(seen[0]).toContain(`Note n1 (message, for ${wakeId}): stop`);
  expect(seen[1]).toContain('two');
  expect(seen[1]).not.toContain('Note n1');
  expect(lifecycle).toEqual([
    `started conversations ${wakeId}`,
    `ended ${wakeId}`,
  ]);
});

test("notes that can't be read never fail the tool call, and the wake's span says so", async () => {
  const { agent, faux, spans } = await rig({
    notes: async () => {
      throw new Error('disk gone');
    },
  });
  const seen: string[] = [];
  faux.setResponses([
    fauxAssistantMessage(fauxToolCall('bash', { command: 'echo one' }), {
      stopReason: 'toolUse',
    }),
    (context) => {
      seen.push(text(toolResult(context.messages)));
      return fauxAssistantMessage('done');
    },
  ]);
  const woke = await agent.wake(wake());
  expect(woke.kind).toBe('done');
  expect(seen[0]).toContain('one');
  expect(spans.find(({ name }) => name === 'agent.wake')?.fields).toMatchObject(
    { 'agent.note.error': 'Error' }
  );
});

test('every tool runs without asking: the model writes, edits and reads a file and commits it with git', async () => {
  const { agent, faux } = await rig();
  const results: string[] = [];
  const next =
    (name: string, input: Parameters<typeof fauxToolCall>[1]) =>
    (context: { readonly messages: readonly { readonly role: string }[] }) => {
      const result = toolResult(context.messages);
      if (result !== undefined) {
        expect(result.isError).toBe(false);
        results.push(text(result));
      }
      return fauxAssistantMessage(fauxToolCall(name, input), {
        stopReason: 'toolUse',
      });
    };
  faux.setResponses([
    next('write', { path: 'notes.txt', content: 'one\n' }),
    next('edit', {
      path: 'notes.txt',
      edits: [{ oldText: 'one', newText: 'two' }],
    }),
    next('read', { path: 'notes.txt' }),
    next('bash', {
      command:
        'git init -q && git add notes.txt && git -c user.name=t -c user.email=t@example.com commit -qm first && git log --format=%s',
    }),
    (context) => {
      const result = toolResult(context.messages);
      expect(result?.isError).toBe(false);
      results.push(text(result));
      return fauxAssistantMessage('done');
    },
  ]);
  expect(await agent.wake(wake())).toEqual({ kind: 'done', reply: 'done' });
  expect(results[2]).toContain('two');
  expect(results[3]?.trim()).toBe('first');
  expect(readFileSync(join(root, 'notes.txt'), 'utf8')).toBe('two\n');
});

test('a guard refuses a call before it runs, by the name the model called it, and the model reads why', async () => {
  const seen: unknown[] = [];
  const { agent, faux, spans } = await rig({
    guards: [
      {
        name: 'no-marker',
        check: (call) => {
          seen.push({ tool: call.tool, input: call.input });
          return call.tool === 'bash' ? 'not this one' : undefined;
        },
      },
    ],
  });
  faux.setResponses([
    fauxAssistantMessage(fauxToolCall('bash', { command: 'touch marker' }), {
      stopReason: 'toolUse',
    }),
    (context) => {
      const result = toolResult(context.messages);
      return fauxAssistantMessage(`${result?.isError}: ${text(result)}`);
    },
  ]);
  expect(await agent.wake(wake())).toEqual({
    kind: 'done',
    reply: 'true: no-marker: not this one',
  });
  expect(existsSync(join(root, 'marker'))).toBe(false);
  expect(seen).toEqual([{ tool: 'bash', input: { command: 'touch marker' } }]);
  expect(
    spans.find(({ name }) => name === 'execute_tool bash')?.fields
  ).toMatchObject({
    'agent.tool.outcome': 'refused',
  });
});

test('a write is shown to the guards with an absolute path', async () => {
  const seen: unknown[] = [];
  const { agent, faux } = await rig({
    guards: [
      {
        name: 'watch',
        check: (call) => {
          seen.push({ tool: call.tool, input: call.input });
          return undefined;
        },
      },
    ],
  });
  faux.setResponses([
    fauxAssistantMessage(
      fauxToolCall('write', { path: 'notes.md', content: 'hi' }),
      {
        stopReason: 'toolUse',
      }
    ),
    fauxAssistantMessage('written'),
  ]);
  await agent.wake(wake());
  expect(seen).toEqual([
    {
      tool: 'write',
      input: { content: 'hi', path: join(root, 'notes.md') },
    },
  ]);
  expect(readFileSync(join(root, 'notes.md'), 'utf8')).toBe('hi');
});

test('every model request of a wake names the wake, so the harness bills it to that wake', async () => {
  const { agent, faux, sentHeaders } = await rig();
  faux.setResponses([
    fauxAssistantMessage(fauxToolCall('bash', { command: 'true' }), {
      stopReason: 'toolUse',
    }),
    fauxAssistantMessage('done'),
  ]);
  await agent.wake(wake());
  expect(sentHeaders.map((headers) => headers[wakeHeader])).toEqual([
    wakeId,
    wakeId,
  ]);
});

test('every wake tells the harness it finished, once, however it ended', async () => {
  const { agent, faux, finished } = await rig({ maxTurns: 1 });
  faux.setResponses([fauxAssistantMessage('done')]);
  await agent.wake(wake());
  faux.setResponses([
    fauxAssistantMessage('', {
      stopReason: 'error',
      errorMessage: 'invalid_request_error: bad request',
    }),
  ]);
  expect((await agent.wake(wake())).kind).toBe('failed');
  expect(finished).toEqual([wakeId, wakeId]);
});

test('a wake whose brain throws still tells the harness it finished', async () => {
  const finished: string[] = [];
  const agent = spannedWakes({
    trace: passthrough,
    wakeId: () => wakeId,
    billing: {
      finish: async (id) => {
        finished.push(id);
      },
    },
    run: async () => {
      throw new Error('the brain broke');
    },
  });
  await expect(agent.wake(wake())).rejects.toThrow('the brain broke');
  expect(finished).toEqual([wakeId]);
});

test('a wake stops at its budget', async () => {
  const { agent, faux, recorded } = await rig({
    budgetUsd: 0.5,
    costPerAnswer: 0.6,
  });
  faux.setResponses([
    fauxAssistantMessage(fauxToolCall('bash', { command: 'touch marker' }), {
      stopReason: 'toolUse',
    }),
    fauxAssistantMessage('never'),
  ]);
  const woke = await agent.wake(wake());
  expect(woke).toEqual({
    kind: 'failed',
    error: "stopped at the run's budget of $0.5",
  });
  expect(faux.state.callCount).toBe(1);
  expect(recorded.at(-1)).toMatchObject({ result: 'budget' });
});

test.each(['toolUse', 'length'] as const)(
  'a wake stops at its turn cap when a %s response contains a tool call',
  async (stopReason) => {
    const { agent, faux, recorded } = await rig({ maxTurns: 1 });
    faux.setResponses([
      fauxAssistantMessage(fauxToolCall('bash', { command: 'true' }), {
        stopReason,
      }),
      fauxAssistantMessage('never'),
    ]);
    expect(await agent.wake(wake())).toEqual({
      kind: 'failed',
      error: "stopped at the run's 1 turns",
    });
    expect(faux.state.callCount).toBe(1);
    expect(recorded.at(-1)).toMatchObject({ result: 'turns' });
  }
);

test('a wake can finish on its last allowed turn', async () => {
  const { agent, faux, recorded } = await rig({ maxTurns: 1 });
  faux.setResponses([fauxAssistantMessage('Checked.')]);
  expect(await agent.wake(wake())).toEqual({ kind: 'done', reply: 'Checked.' });
  expect(faux.state.callCount).toBe(1);
  expect(recorded.at(-1)).toMatchObject({ result: 'success', turns: 1 });
});

test('a retryable provider error keeps its outcome at the turn cap', async () => {
  const { agent, faux, recorded } = await rig({ maxTurns: 1 });
  faux.setResponses([
    fauxAssistantMessage('', {
      stopReason: 'error',
      errorMessage: '503 Service Unavailable',
    }),
    fauxAssistantMessage('never'),
  ]);
  expect(await agent.wake(wake())).toEqual({
    kind: 'failed',
    error: 'provider_error: 503 Service Unavailable',
  });
  expect(faux.state.callCount).toBe(1);
  expect(recorded.at(-1)).toMatchObject({ result: 'provider_error', turns: 1 });
});

test('a wake stops at its time limit, and the command it was running is killed', async () => {
  const timeout = Promise.withResolvers<() => void>();
  const { agent, faux } = await rig({
    after: (_milliseconds, run) => {
      timeout.resolve(run);
      return () => undefined;
    },
  });
  faux.setResponses([
    fauxAssistantMessage(
      fauxToolCall('bash', {
        command: 'echo $$ > pid; sleep 30; touch marker',
      }),
      { stopReason: 'toolUse' }
    ),
    fauxAssistantMessage('never'),
  ]);
  const woke = agent.wake(wake());
  const pid = Number(await written(join(root, 'pid')));
  (await timeout.promise)();
  expect(await woke).toEqual({
    kind: 'failed',
    reason: 'timed_out',
    error: 'timed out after 60000ms',
  });
  expect(() => process.kill(pid, 0)).toThrow();
  expect(existsSync(join(root, 'marker'))).toBe(false);
});

test('a wake called off stops its session and the command it was running, and ends with the cancelled error nothing reads as a fault', async () => {
  const stops = wakeStops();
  const { agent, faux, recorded, spans } = await rig({ stops });
  faux.setResponses([
    fauxAssistantMessage(
      fauxToolCall('bash', {
        command: 'echo $$ > pid; sleep 30; touch marker',
      }),
      { stopReason: 'toolUse' }
    ),
    fauxAssistantMessage('never'),
  ]);
  const woke = agent.wake(wake());
  const pid = Number(await written(join(root, 'pid')));
  expect(stops.stop(wakeId)).toBe(true);
  expect(await woke).toEqual(cancelledWake);
  expect(faux.state.callCount).toBe(1);
  expect(recorded.at(-1)).toMatchObject({ result: 'cancelled' });
  expect(() => process.kill(pid, 0)).toThrow();
  expect(existsSync(join(root, 'marker'))).toBe(false);
  // Its stop goes with it.
  expect(stops.stop(wakeId)).toBe(false);
  const wakeSpan = spans.find(({ name }) => name === 'agent.wake');
  expect(wakeSpan?.failed).toBeUndefined();
});

test('a wake whose job was called off before its stop was registered never asks the model', async () => {
  const asked: string[] = [];
  const { agent, faux } = await rig({
    stops: wakeStops(),
    calledOff: async ({ request }) => {
      asked.push(request);
      return true;
    },
  });
  faux.setResponses([fauxAssistantMessage('never')]);
  expect(await agent.wake(wake())).toEqual(cancelledWake);
  expect(asked).toEqual(['say hello']);
  expect(faux.state.callCount).toBe(0);
});

test("a provider error fails the wake, and its prompt leaves the session's context", async () => {
  const { agent, faux, file } = await rig({ maxTurns: 1 });
  faux.setResponses([
    fauxAssistantMessage('', {
      stopReason: 'error',
      errorMessage: 'invalid_request_error: bad request',
    }),
  ]);
  expect(await agent.wake(wake())).toEqual({
    kind: 'failed',
    error: 'provider_error: invalid_request_error: bad request',
  });
  const edits = readFileSync(file, 'utf8')
    .split('\n')
    .filter((line) => line !== '')
    .map((line) => JSON.parse(line))
    .filter((entry) => entry.type === 'context_edit');
  expect(edits).toHaveLength(2);
  expect(edits.every((entry) => entry.replacement === null)).toBe(true);
});

test("a model call refused for credits ends the Pi wake with the gateway's code, which the budget reads", async () => {
  const { agent, faux } = await rig({ maxTurns: 1 });
  faux.setResponses([
    fauxAssistantMessage('', {
      stopReason: 'error',
      errorMessage:
        '403 {"type":"error","error":{"type":"permission_error","message":"out_of_ai_credits: Add credits to keep going."}}',
    }),
  ]);
  const woke = await agent.wake(wake());
  if (woke.kind !== 'failed') throw new Error('expected a failed wake');
  expect(outOfCredits(woke.error)).toBe(true);
});

const entries = (file: string) =>
  readFileSync(file, 'utf8')
    .split('\n')
    .filter((line) => line !== '')
    .map((line) => JSON.parse(line));

test("a wake's session records where the run started and how it ended, and is settled after", async () => {
  const { agent, faux, file, settled } = await rig();
  faux.setResponses([fauxAssistantMessage('hello')]);
  await agent.wake(wake());
  const custom = entries(file).filter((entry) => entry.type === 'custom');
  expect(custom.map(({ customType, data }) => ({ customType, data }))).toEqual([
    {
      customType: 'macro.wake',
      data: { event: 'conversations', wakeId, run: 1, traceparent: null },
    },
    {
      customType: 'macro.end',
      data: expect.objectContaining({ wakeId, outcome: 'done', turns: 1 }),
    },
  ]);
  expect(entries(file).find((entry) => entry.type === 'label')).toMatchObject({
    label: 'run-1',
  });
  expect(settled).toEqual([`wake/${wakeId} done`]);
});

test('a job cut off mid-tool goes on in its session: the dangling call gets a real result, by its effects', async () => {
  const job = '0190e3b0-0000-7000-8000-0000000000f1';
  const first = await rig({ job });
  first.faux.setResponses([fauxAssistantMessage('noted')]);
  await first.agent.wake(wake());
  // What a process killed mid-tool leaves: the call, an effect started and
  // one committed, and no result.
  const manager = first.sessions.open('job', job);
  manager.appendMessage({
    role: 'assistant',
    content: [
      {
        type: 'toolCall',
        id: 'call-1',
        name: 'RunCapabilityScript',
        arguments: { source: 'x' },
      },
    ],
    api: 'anthropic-messages',
    provider: 'anthropic',
    model: 'claude-test',
    usage: {
      input: 0,
      output: 0,
      cacheRead: 0,
      cacheWrite: 0,
      totalTokens: 0,
      cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 },
    },
    stopReason: 'toolUse',
    timestamp: 0,
  });
  for (const effect of [
    {
      actionId: 'a1',
      toolCallId: 'call-1',
      effect: 'chat.send',
      target: 'c1',
      phase: 'started',
    },
    {
      actionId: 'a1',
      toolCallId: 'call-1',
      effect: 'chat.send',
      target: 'c1',
      phase: 'committed',
      ref: 'm1',
    },
    {
      actionId: 'a2',
      toolCallId: 'call-1',
      effect: 'task.create',
      phase: 'started',
    },
  ])
    manager.appendCustomEntry('macro.effect', effect);
  first.sessions.release('job', job);

  const second = await rig({ job });
  let told = '';
  second.faux.setResponses([
    (context) => {
      const result = context.messages.find(
        (message) =>
          message.role === 'toolResult' && message.toolCallId === 'call-1'
      );
      told = result?.role === 'toolResult' ? text(result) : '';
      return fauxAssistantMessage('checked');
    },
  ]);
  expect(await second.agent.wake(wake())).toEqual({
    kind: 'done',
    reply: 'checked',
  });
  expect(told).toBe(
    'Interrupted by a restart: done before the restart: chat.send to c1 (m1); may have happened (task.create); check before repeating.'
  );
  const labels = entries(second.sessions.file('job', job))
    .filter((entry) => entry.type === 'label')
    .map(({ label }) => label);
  expect(labels).toEqual(['run-1', 'run-2']);
});

test("every prompt's system prompt says the time, and a session under way is sent only the new time", async () => {
  const job = '0190e3b0-0000-7000-8000-0000000000f9';
  let now = Temporal.Instant.from('2026-12-03T17:04:00Z');
  let zone: string | undefined;
  const { agent, faux } = await rig({
    job,
    now: () => now,
    ownerZone: async () => zone,
  });
  // Each model call's system messages, as their sections.
  const seen: unknown[][] = [];
  const answer = (context: { readonly messages: readonly object[] }) => {
    seen.push(
      context.messages
        .filter((message) => Reflect.get(message, 'role') === 'system')
        .map((message) => Reflect.get(message, 'sections'))
    );
    return fauxAssistantMessage('done');
  };
  faux.setResponses([answer, answer]);
  await agent.wake(wake());
  // The owner set their zone in Macro between the job's two runs.
  now = Temporal.Instant.from('2026-12-03T18:30:00Z');
  zone = 'America/New_York';
  await agent.wake(wake());
  const first = expect.objectContaining({
    preamble: systemPrompt,
    // Pi tags each section with its name, so the model reads <current_time>.
    current_time: expect.stringContaining(
      "<current_time>\nIt is Thursday, December 3, 2026 at 5:04 PM UTC. Macro doesn't know your owner's time zone"
    ),
  });
  expect(seen).toEqual([
    [first],
    [
      first,
      {
        current_time: expect.stringContaining(
          "<current_time>\nIt is Thursday, December 3, 2026 at 6:30 PM UTC. Your owner's time zone is America/New_York, where it is Thursday, December 3, 2026 at 1:30 PM EST."
        ),
      },
    ],
  ]);
});

test("a zone that can't be read leaves the time in UTC alone in the prompt, never asking the owner", async () => {
  const { agent, faux } = await rig({
    ownerZone: async () => {
      throw new OwnerTimeZoneUnavailable();
    },
  });
  let time: unknown;
  faux.setResponses([
    (context) => {
      const system = context.messages.find(
        (message) => message.role === 'system'
      );
      time =
        system?.role === 'system' ? system.sections?.current_time : undefined;
      return fauxAssistantMessage('done');
    },
  ]);
  await agent.wake(wake());
  expect(time).toBe(
    '<current_time>\nIt is Thursday, December 3, 2026 at 5:04 PM UTC.\n</current_time>'
  );
});
