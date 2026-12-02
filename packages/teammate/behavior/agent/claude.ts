import {
  createSdkMcpServer,
  type McpStdioServerConfig,
  type Options,
  type SDKMessage,
  type SpawnedProcess,
  type SpawnOptions,
  tool,
} from '@anthropic-ai/claude-agent-sdk';
import type { Agent, EventContext } from '@macro-inc/muppet/core/agent';
import { z } from 'zod';
import { maskSecretsIn } from '../redaction/index.ts';
import {
  desktopStatus,
  desktopStatusAttribute,
  failedResult,
  type ScreenDriver,
} from './computer.ts';
import type { Guard } from './guard.ts';
import { packagedPlugin } from './skills.ts';
import { passthrough, type Trace } from './trace.ts';
import {
  capabilityTools,
  endedEntry,
  mainLoopHeader,
  type Profile,
  spannedWakes,
  startedEntry,
  timedOutPrefix,
  toolGate,
  toolMaskedAttribute,
  type WakeTool,
  wakePrompt,
} from './wake.ts';

/** The name of the agent's own MCP server, which no server it is given may take. */
export const capabilityServer = 'agent';
const server = capabilityServer;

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

/**
 * Marks this query's model requests as the agent's main loop (Claude Code
 * sends `ANTHROPIC_CUSTOM_HEADERS` with each). With the wake's
 * `traceparent`, each model request's gateway span is a child of the wake,
 * so a wake's model calls are in its trace.
 */
export const mainLoop = (
  env: Readonly<Record<string, string>>,
  traceparent?: string
): Record<string, string> => {
  const headers = [
    `${mainLoopHeader.name}: ${mainLoopHeader.value}`,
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

/** One of the wake's own tools, on the SDK's MCP server. */
const sdkTool = <Shape extends z.ZodRawShape>(wakeTool: WakeTool<Shape>) =>
  tool(wakeTool.name, wakeTool.description, wakeTool.shape, async (input) => {
    // The SDK has checked the input against the shape; parsing it again gives it zod's type.
    const { text, isError } = await wakeTool.run(
      z.object(wakeTool.shape).parse(input)
    );
    return {
      content: [{ type: 'text' as const, text }],
      ...(isError ? { isError } : {}),
    };
  });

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
  /** How many times this process was stopped so far (`processStops`), so a desktop call the process was stopped during says so. */
  readonly processStopped?: () => number;
  /** Told each wake's id as it starts, with its event (`wakes.ts`). */
  readonly started?: (event: EventContext, id: string) => void | Promise<void>;
  /** Events whose request already shows their data (a reply's messages), so it isn't sent twice. */
  readonly shownInRequest?: readonly string[];
}): Agent =>
  spannedWakes({
    trace,
    wakeId,
    started,
    run: async ({ request, systemPrompt, event, state }, id, span) => {
      const [runScript, describe] = capabilityTools(state, id, span);
      let toolMasked = 0;
      const capabilities = createSdkMcpServer({
        name: server,
        tools: [sdkTool(runScript), sdkTool(describe)],
      });

      const { budgetUsd, timeoutMs, maxTurns, cwd, directories } =
        profile(event);
      const env = mainLoop(
        Object.fromEntries(
          Object.entries(await environment()).flatMap(([name, value]) =>
            value === undefined ? [] : [[name, value]]
          )
        ),
        span.traceparent()
      );
      const gate = toolGate({
        guards,
        environment: env,
        event,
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

      try {
        for await (const message of run({
          prompt: wakePrompt(request, event, shownInRequest),
          options: {
            model,
            cwd,
            additionalDirectories: [...directories],
            maxBudgetUsd: budgetUsd,
            ...(maxTurns === undefined ? {} : { maxTurns }),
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
            // Skills the package ships, and nothing from the machine's or the repository's own.
            plugins: [{ type: 'local', path: packagedPlugin }],
            hooks: {
              PreToolUse: [
                {
                  hooks: [
                    async (input) => {
                      if (input.hook_event_name !== 'PreToolUse') return {};
                      const reason = await gate.check({
                        id: input.tool_use_id,
                        tool: input.tool_name,
                        input: input.tool_input,
                        cwd: input.cwd,
                      });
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
                      gate.finish(
                        input.tool_use_id,
                        failedResult(input.tool_response) ? 'error' : 'ok'
                      );
                      if (fileTools.includes(input.tool_name)) return {};
                      const clean = maskSecretsIn(input.tool_response);
                      if (clean.count === 0) return {};
                      toolMasked += clean.count;
                      span.set(toolMaskedAttribute, toolMasked);
                      return {
                        hookSpecificOutput: {
                          hookEventName: 'PostToolUse',
                          updatedToolOutput: clean.value,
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
                      if (input.hook_event_name === 'PostToolUseFailure')
                        gate.finish(
                          input.tool_use_id,
                          input.is_interrupt === true ? 'interrupted' : 'error'
                        );
                      return {};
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
            span.set(
              desktopStatusAttribute,
              desktopStatus(message.mcp_servers)
            );
            await record(startedEntry(event, session));
          }
          if (message.type === 'result') {
            span.set('agent.cost_usd', message.total_cost_usd);
            span.set('agent.turns', message.num_turns);
            await record(
              endedEntry(event, {
                sessionId: message.session_id,
                result: message.subtype,
                costUsd: message.total_cost_usd,
                turns: message.num_turns,
                ms: message.duration_ms,
              })
            );
            return message.subtype === 'success'
              ? { kind: 'done', reply: message.result }
              : { kind: 'failed', error: message.subtype };
          }
        }
        return { kind: 'failed', error: 'session ended without a result' };
      } catch (error) {
        if (!late) throw error;
        await record(
          endedEntry(event, {
            sessionId: session,
            result: 'timeout',
            ms: timeoutMs,
          })
        );
        return { kind: 'failed', error: `${timedOutPrefix}${timeoutMs}ms` };
      } finally {
        cancel();
        await gate.settle();
      }
    },
  });
