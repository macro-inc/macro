import {
  createSdkMcpServer,
  type McpStdioServerConfig,
  type Options,
  type SDKMessage,
  type SpawnedProcess,
  type SpawnOptions,
  tool,
} from '@anthropic-ai/claude-agent-sdk';
import type {
  Agent,
  EventContext,
  WakeContext,
  Woke,
} from '@macro-inc/muppet/core/agent';
import { z } from 'zod';
import { maskedJson, maskSecretsIn } from '../redaction/index.ts';
import {
  desktopActions,
  desktopStatus,
  desktopStatusAttribute,
  failedResult,
  type ScreenDriver,
} from './computer.ts';
import { type Guard, refusal } from './guard.ts';

/** The name of the agent's own MCP server, which no server it is given may take. */
export const capabilityServer = 'agent';

const wakeSpan = 'agent.wake';

/** How many secrets were masked out of a wake's script results; never which. */
export const scriptMaskedAttribute = 'agent.script_secrets_masked';

/** How many were masked out of its other tools' output (a shell, the desktop's accessibility tree). */
export const toolMaskedAttribute = 'agent.tool_output_secrets_masked';

/**
 * Tools whose output is a file's content, which the model may write back
 * or copy into an edit: masked, a token in a file the agent edits would be
 * replaced by its mask, or an edit's text wouldn't match the file.
 */
const fileTools: readonly string[] = [
  'Read',
  'Grep',
  'Write',
  'Edit',
  'MultiEdit',
  'NotebookEdit',
];

/** What code inside a span may record on it: ids, counts and outcomes. */
export type TraceSpan = {
  readonly set: (name: string, value: string | number | boolean) => void;
  /** This span's W3C trace context, for a child process. */
  readonly traceparent: () => string | undefined;
  /** Marks the span failed (error status), with a category, never error text. */
  readonly fail?: (category: string) => void;
};

/**
 * Runs `run` inside a span named `name` (the Telemetry facade, injected): a
 * child of the active span, or of `parent` (a W3C `traceparent` another run
 * or process recorded) when one is given.
 */
export type Trace = <Value>(
  name: string,
  run: (span: TraceSpan) => Promise<Value>,
  parent?: string
) => Promise<Value>;

/** A trace that records nothing. */
export const passthrough: Trace = (_name, run) =>
  run({ set: () => undefined, traceparent: () => undefined });
const server = capabilityServer;

/**
 * Marks this query's model requests as the agent's main loop (Claude Code
 * sends `ANTHROPIC_CUSTOM_HEADERS` with each), so the harness gives it, and
 * no side query, the notices of a person taking over its screen. With the
 * wake's `traceparent`, each model request's gateway span is a child of the
 * wake, so a wake's model calls are in its trace.
 */
export const mainLoop = (
  env: Readonly<Record<string, string>>,
  traceparent?: string
): Record<string, string> => {
  const headers = [
    'x-macro-agent-loop: main',
    ...(traceparent === undefined ? [] : [`traceparent: ${traceparent}`]),
  ].join('\n');
  const given = env.ANTHROPIC_CUSTOM_HEADERS;
  return {
    ...env,
    ANTHROPIC_CUSTOM_HEADERS:
      given === undefined || given === '' ? headers : `${given}\n${headers}`,
  };
};

/** The SDK's `query`, as much of it as a wake uses. */
export type Query = (params: {
  readonly prompt: string;
  readonly options?: Options;
}) => AsyncIterable<SDKMessage>;

/** How one wake is run: what it may spend, how long it may take, and where it works. */
export type Profile = {
  readonly budgetUsd: number;
  readonly timeoutMs: number;
  readonly cwd: string;
  /** Other directories the run may work in. */
  readonly directories: readonly string[];
};

/**
 * The agent as Claude Code, through the Claude Agent SDK. Like lib's
 * `claudeCode`, each wake is one session with the code-mode tools, and on top
 * of that it pins the model, runs as the agent and nobody else, holds every
 * tool call to the guards, and ends a wake at its budget or its time limit.
 */
export const agentClaude = ({
  query: run,
  claude,
  mcpServers,
  model,
  profile,
  environment,
  after,
  guards,
  record,
  sandbox,
  wakeId,
  trace = passthrough,
  screenDriver,
  ownerRefused,
  processStopped = () => 0,
  started,
  shownInRequest = [],
  notes,
  running,
}: {
  /** The SDK's `query`, injected. */
  readonly query: Query;
  /** The `claude` program to run, from PATH: the image's wrapper, which signs in on its own when no Anthropic gateway is given. */
  readonly claude: () => string;
  /** Stdio MCP servers every wake has beside its capabilities, e.g. computer use. */
  readonly mcpServers: Readonly<Record<string, McpStdioServerConfig>>;
  readonly model: string;
  /** Chooses how a wake is run from the event that led to it. */
  readonly profile: (event: EventContext) => Profile;
  /** The whole environment a run gets: nothing it isn't given here. An undefined value is a variable the run must not have. */
  readonly environment: () => Promise<
    Readonly<Record<string, string | undefined>>
  >;
  /** Calls `run` after this long, unless the returned function is called first. */
  readonly after: (milliseconds: number, run: () => void) => () => void;
  readonly guards: readonly Guard[];
  /** Receives a line when a wake starts and one when it ends, for the log. */
  readonly record: (entry: object) => Promise<void>;
  /** On a computer: the argv prefix Claude Code is started under (`Startup.sandbox`), and how to start a process. */
  readonly sandbox?: {
    readonly argv: readonly string[];
    readonly spawn: (
      argv: readonly string[],
      options: Omit<SpawnOptions, 'command' | 'args'>
    ) => SpawnedProcess;
  };
  /** A fresh UUIDv7 for each wake: its scripts' calls carry it, and its span records it. */
  readonly wakeId: () => string;
  /** Runs `run` inside a span named `name`; spans record ids, counts and outcomes, never content. */
  readonly trace?: Trace;
  /** Who drives the computer's screen: a desktop call runs only while the agent does, and its span records who drove. Required: without it nothing would hold a desktop call. */
  readonly screenDriver: () => Promise<ScreenDriver>;
  /** A desktop call was refused because the owner drives (`desktopActions`' `ownerRefused`). */
  readonly ownerRefused?: () => Promise<void>;
  /** How many times this process was stopped so far (`processStops`), so a desktop call that a take-over froze says so. */
  readonly processStopped?: () => number;
  /** Told each wake's id as it starts, with its event (`wakes.ts`). */
  readonly started?: (event: EventContext, id: string) => void;
  /** Events whose request already shows their data (a reply's messages), so it isn't sent twice. */
  readonly shownInRequest?: readonly string[];
  /**
   * A running wake's notes (a message about its job, a change to its
   * computer), as one text, each taken once: shown to it after each tool
   * call. Undefined when there are none.
   */
  readonly notes: (wakeId: string) => Promise<string | undefined>;
  /**
   * Told as each wake starts (with its event and request: a job's run is
   * known by the request it is asked) and as it ends, so others can find it
   * while it runs.
   */
  readonly running: {
    readonly started: (
      wake: Pick<WakeContext, 'event' | 'request'>,
      wakeId: string
    ) => Promise<void>;
    readonly ended: (wakeId: string) => Promise<void>;
  };
}): Agent => {
  // A note that can't be read now waits for the next tool call: it never
  // fails this one. A subagent's tool call never takes them: it would see
  // them in its own context, and the run never would.
  const notesFor = (
    id: string,
    input: { readonly agent_id?: string },
    span: TraceSpan
  ): Promise<string | undefined> =>
    input.agent_id === undefined
      ? notes(id).catch((error: unknown) => {
          // The tool call goes on; the notes wait for the next one.
          span.set(
            'agent.note.error',
            error instanceof Error ? error.name : 'unknown'
          );
          return undefined;
        })
      : Promise.resolve(undefined);
  const wakeOnce = async (
    { request, systemPrompt, event, state }: WakeContext,
    id: string,
    span: TraceSpan
  ): Promise<Woke> => {
    // What a script returns or logs, and what other tools print, goes to the
    // model and its transcript with the secrets in it masked; the wake's span
    // counts them.
    let scriptMasked = 0;
    let toolMasked = 0;
    const capabilities = createSdkMcpServer({
      name: server,
      tools: [
        tool(
          'RunCapabilityScript',
          'Type-check a TypeScript module that exports `async function main({ context, log })`, then run it with your context, and get back what main returned and everything it passed to log, or the type errors that kept it from running. Use it to use your capabilities.',
          { source: z.string() },
          async ({ source }) => {
            const executed = await state.code.execute(source, { wakeId: id });
            const result = maskedJson(executed);
            if (result.count > 0) {
              scriptMasked += result.count;
              span.set(scriptMaskedAttribute, scriptMasked);
            }
            return {
              content: [{ type: 'text', text: result.value }],
              isError: executed.kind === 'failed',
            };
          }
        ),
        tool(
          'DescribeCapabilities',
          'Read the full docs of capabilities in your catalog, or of single functions by name, several at once.',
          { names: z.array(z.string()) },
          async ({ names }) => ({
            content: [{ type: 'text', text: await state.code.describe(names) }],
          })
        ),
      ],
    });

    const { budgetUsd, timeoutMs, cwd, directories } = profile(event);
    const env = mainLoop(
      Object.fromEntries(
        Object.entries(await environment()).flatMap(([name, value]) =>
          value === undefined ? [] : [[name, value]]
        )
      ),
      span.traceparent()
    );
    const desktop = desktopActions({
      trace,
      driver: screenDriver,
      ownerRefused,
      stopped: processStopped,
      parent: span.traceparent(),
    });
    const abort = new AbortController();
    let late = false;
    let session: string | undefined;
    const cancel = after(timeoutMs, () => {
      late = true;
      abort.abort();
    });

    // A request that already shows its event's data gets only its name, so
    // the model reads each message once.
    const prompt = shownInRequest.includes(event.name)
      ? [request, `This was prompted by a "${event.name}" event.`].join('\n\n')
      : [
          request,
          `This was prompted by a "${event.name}" event:`,
          JSON.stringify(event.payload, null, 2),
        ].join('\n\n');

    try {
      for await (const message of run({
        prompt,
        options: {
          model,
          cwd,
          additionalDirectories: [...directories],
          maxBudgetUsd: budgetUsd,
          abortController: abort,
          env,
          pathToClaudeCodeExecutable: claude(),
          // On a computer the enrollment's credentials are hidden from Claude
          // Code: it runs inside the sandbox, and only this process sees them.
          ...(sandbox === undefined || sandbox.argv.length === 0
            ? {}
            : {
                spawnClaudeCodeProcess: ({ command, args, ...options }) =>
                  sandbox.spawn([...sandbox.argv, command, ...args], options),
              }),
          mcpServers: { ...mcpServers, [server]: capabilities },
          systemPrompt: {
            type: 'preset',
            preset: 'claude_code',
            append: systemPrompt,
          },
          // Only what is passed here: the machine's own Claude settings belong to its user's sessions.
          settingSources: [],
          hooks: {
            PreToolUse: [
              {
                hooks: [
                  async (input) => {
                    if (input.hook_event_name !== 'PreToolUse') return {};
                    const reason = await desktop.start(
                      input.tool_use_id,
                      input.tool_name,
                      refusal(guards, {
                        tool: input.tool_name,
                        input: input.tool_input,
                        cwd: input.cwd,
                        environment: env,
                        event,
                      })
                    );
                    return reason === undefined
                      ? {}
                      : {
                          hookSpecificOutput: {
                            hookEventName: 'PreToolUse',
                            permissionDecision: 'deny',
                            permissionDecisionReason: reason,
                          },
                        };
                  },
                ],
              },
            ],
            PostToolUse: [
              {
                hooks: [
                  async (input) => {
                    if (input.hook_event_name !== 'PostToolUse') return {};
                    desktop.finish(
                      input.tool_use_id,
                      failedResult(input.tool_response) ? 'error' : 'ok'
                    );
                    const noted = await notesFor(id, input, span);
                    const clean = fileTools.includes(input.tool_name)
                      ? undefined
                      : maskSecretsIn(input.tool_response);
                    const masked =
                      clean === undefined || clean.count === 0
                        ? undefined
                        : clean.value;
                    if (clean !== undefined && clean.count > 0) {
                      toolMasked += clean.count;
                      span.set(toolMaskedAttribute, toolMasked);
                    }
                    if (masked === undefined && noted === undefined) return {};
                    return {
                      hookSpecificOutput: {
                        hookEventName: 'PostToolUse',
                        ...(masked === undefined
                          ? {}
                          : { updatedToolOutput: masked }),
                        ...(noted === undefined
                          ? {}
                          : { additionalContext: noted }),
                      },
                    };
                  },
                ],
              },
            ],
            PostToolUseFailure: [
              {
                hooks: [
                  async (input) => {
                    if (input.hook_event_name !== 'PostToolUseFailure')
                      return {};
                    desktop.finish(
                      input.tool_use_id,
                      input.is_interrupt === true ? 'interrupted' : 'error'
                    );
                    const noted = await notesFor(id, input, span);
                    return noted === undefined
                      ? {}
                      : {
                          hookSpecificOutput: {
                            hookEventName: 'PostToolUseFailure',
                            additionalContext: noted,
                          },
                        };
                  },
                ],
              },
            ],
          },
          // The agent runs unattended, so nothing waits on approval; the guards are the limit.
          permissionMode: 'bypassPermissions',
          allowDangerouslySkipPermissions: true,
        },
      })) {
        // The session id ties this wake to its transcript, so it can be traced while it runs.
        if (message.type === 'system' && message.subtype === 'init') {
          session = message.session_id;
          span.set(desktopStatusAttribute, desktopStatus(message.mcp_servers));
          await record({
            event: event.name,
            phase: 'start',
            session_id: session,
          });
        }
        if (message.type === 'result') {
          span.set('agent.cost_usd', message.total_cost_usd);
          span.set('agent.turns', message.num_turns);
          await record({
            event: event.name,
            session_id: message.session_id,
            result: message.subtype,
            cost_usd: message.total_cost_usd,
            turns: message.num_turns,
            ms: message.duration_ms,
          });
          return message.subtype === 'success'
            ? { kind: 'done', reply: message.result }
            : { kind: 'failed', error: message.subtype };
        }
      }
      return { kind: 'failed', error: 'session ended without a result' };
    } catch (error) {
      if (!late) throw error;
      await record({
        event: event.name,
        session_id: session,
        result: 'timeout',
        ms: timeoutMs,
      });
      return { kind: 'failed', error: `timed out after ${timeoutMs}ms` };
    } finally {
      cancel();
      await desktop.settle();
    }
  };
  return {
    wake: (wake) =>
      trace(wakeSpan, async (span) => {
        const id = wakeId();
        started?.(wake.event, id);
        span.set('agent.event', wake.event.name);
        span.set('agent.wake_id', id);
        await running.started(wake, id);
        try {
          const woke = await wakeOnce(wake, id, span);
          span.set('agent.outcome', woke.kind);
          return woke;
        } finally {
          await running.ended(id);
        }
      }),
  };
};
