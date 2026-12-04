/**
 * The agent on Pi (`@earendil-works/pi-coding-agent`): each wake is one Pi
 * session in this process, with exactly the composer's system prompt, the
 * wake's own tools, Pi's `bash`/`read`/`write`/`edit` running in a sandboxed
 * tool host, and the computer's desktop tools. Nothing asks before a tool
 * runs: there are no permission prompts and no approvals. Every call is held
 * only to the guards (refusals of named mistakes, never a question); a wake
 * ends at its budget or its time limit; and its session file is the record
 * of what the model saw and did. The tool host is sandboxed so its commands
 * can't read the agent's credentials; that hides keys and asks nothing.
 */
import type { AssistantMessage } from '@earendil-works/pi-ai';
import {
  type AgentSession,
  type createBashToolDefinition,
  type createEditToolDefinition,
  type createReadToolDefinition,
  type createWriteToolDefinition,
  defineTool,
  type ExtensionFactory,
  type SessionManager,
  type ToolDefinition,
} from '@earendil-works/pi-coding-agent';
import type {
  Agent,
  EventContext,
  WakeContext,
  Woke,
} from '@macro-inc/muppet/core/agent';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { match } from 'ts-pattern';
import { Type } from 'typebox';
import { z } from 'zod';
import { traceparentVariable } from '../../context/telemetry.ts';
import { wakeHeader } from '../../context/wake-header.ts';
import { maskSecrets } from '../../redaction/index.ts';
import {
  desktopStatus,
  desktopStatusAttribute,
  type ScreenDriver,
} from '../computer.ts';
import { type Guard, scriptTool } from '../guard.ts';
import { type Roles, wakeRole } from '../roles.ts';
import { passthrough, type Trace, type TraceSpan } from '../trace.ts';
import {
  answerText,
  type Billing,
  cancelledError,
  capabilityTools,
  endedEntry,
  mainLoopHeader,
  type Profile,
  spannedWakes,
  startedEntry,
  toldStatus,
  toolGate,
  toolMaskedAttribute,
  type WakeStatus,
  type WakeStops,
  type WakeTool,
  wakePrompt,
} from '../wake.ts';
import { type ModelChoice, modelName, type Thinking } from './models.ts';
import { dangling } from './resume.ts';
import { guardCall, hostToolDefinitions, unmaskedHostTools } from './tools.ts';

/** Tools whose output isn't masked here: a file's content, and a script's result, masked where it runs. */
const unmaskedTools: readonly string[] = [...unmaskedHostTools, scriptTool];

/** The custom entries a run writes into its session: where it starts, and how it ended. */
export const wakeEntry = 'macro.wake';
export const endEntry = 'macro.end';

/** The outcome an end entry records, if it records one. */
const ranTo = (data: unknown): string | undefined => {
  const parsed = z.object({ outcome: z.string() }).safeParse(data);
  return parsed.success ? parsed.data.outcome : undefined;
};

/** What a session belongs to: one per wake, job, call or side decision. */
export type SessionKind = 'wake' | 'job' | 'call' | 'side';

/** The teammate's session files: this process is the only writer of each. */
export type Sessions = {
  /** The live session of one thread, made when it doesn't exist. */
  readonly open: (kind: SessionKind, id: string) => SessionManager;
  /** Done with it for now: the next `open` reads it again. */
  readonly release: (kind: SessionKind, id: string) => void;
};

/** Pi's operations for its own tools, in the tool host (`context/tool-host`). */
export type ToolHost = {
  readonly bash: NonNullable<
    NonNullable<Parameters<typeof createBashToolDefinition>[1]>['operations']
  >;
  readonly read: NonNullable<
    NonNullable<Parameters<typeof createReadToolDefinition>[1]>['operations']
  >;
  readonly write: NonNullable<
    NonNullable<Parameters<typeof createWriteToolDefinition>[1]>['operations']
  >;
  readonly edit: NonNullable<
    NonNullable<Parameters<typeof createEditToolDefinition>[1]>['operations']
  >;
  readonly close: () => Promise<void>;
};

/** Tools from outside (the desktop's MCP server), for one wake. */
export type ExtraTools = {
  readonly tools: readonly ToolDefinition[];
  /** Each server's state as the wake starts (`connected` or `failed`). */
  readonly servers: readonly {
    readonly name: string;
    readonly status: string;
  }[];
  readonly close: () => Promise<void>;
};

/** Opens a Pi session (`context/pi.ts`): Pi's model runtime and resources, with nothing discovered. */
export type OpenSession = (options: {
  readonly cwd: string;
  readonly systemPrompt: string;
  readonly model: ModelChoice;
  readonly thinking: Thinking;
  readonly sessionManager: SessionManager;
  readonly tools: readonly ToolDefinition[];
  readonly hooks: ExtensionFactory;
}) => Promise<AgentSession>;

/** A run that has ended and left its session, for its digest. */
export type RunEnded = {
  readonly wakeId: string;
  /** The event that woke it, e.g. `conversations`. */
  readonly event: string;
  readonly session: { readonly kind: SessionKind; readonly id: string };
  /** Set when the run continued a job's session. */
  readonly jobId?: string;
  /** `cancelled`: the wake was called off (`WakeStops`, a job cancelled). */
  readonly outcome: 'done' | 'failed' | 'timed_out' | 'cancelled';
  readonly reason?:
    | 'budget'
    | 'turns'
    | 'provider_error'
    | 'no_reply'
    | 'error';
  readonly costUsd: number;
  readonly turns: number;
  /** ISO 8601. */
  readonly startedAt: string;
  readonly endedAt: string;
  /** The wake span's trace, to find the wake by. */
  readonly traceId?: string;
};

/** How a wake ended, as its log line and span record it. */
type Outcome =
  | { readonly kind: 'done'; readonly reply: string }
  | { readonly kind: 'budget' }
  | { readonly kind: 'turns' }
  | { readonly kind: 'timeout' }
  /** Called off (`WakeStops`, a job cancelled). */
  | { readonly kind: 'cancelled' }
  | { readonly kind: 'provider_error'; readonly error: string }
  | { readonly kind: 'no_reply' };

/** One of the wake's own tools as a Pi tool: its zod shape, as JSON Schema, is the tool's parameters. */
export const piTool = <Shape extends z.ZodRawShape>(
  wakeTool: WakeTool<Shape>
) => {
  const schema = z.object(wakeTool.shape);
  return defineTool({
    name: wakeTool.name,
    label: wakeTool.name,
    description: wakeTool.description,
    parameters: Type.Unsafe<z.infer<typeof schema>>(z.toJSONSchema(schema)),
    execute: async (toolCallId, input) => {
      const answer = await wakeTool.run(schema.parse(input), toolCallId);
      // Pi shows a thrown error to the model as the tool's failed result.
      if (answer.isError) throw new Error(answerText(answer));
      // Text, then the images a capability showed: pi-ai's TextContent and ImageContent.
      return { content: [...answer.content], details: {} };
    },
  });
};

const lastAssistant = (session: AgentSession): AssistantMessage | undefined =>
  session.messages.findLast(
    (message): message is AssistantMessage => message.role === 'assistant'
  );

const replyText = (message: AssistantMessage): string =>
  message.content
    .flatMap((block) => (block.type === 'text' ? [block.text] : []))
    .join('');

/**
 * A span opened now and ended later (by Pi's events): `end` sets what is
 * known by then and closes it. A span's own failure never fails the wake.
 */
const openSpan = (trace: Trace, name: string, parent: string | undefined) => {
  const ended = Promise.withResolvers<(span: TraceSpan) => void>();
  const opened = Promise.withResolvers<string | undefined>();
  const done = trace(
    name,
    async (span) => {
      opened.resolve(span.traceparent());
      (await ended.promise)(span);
    },
    parent
  ).catch(() => undefined);
  return {
    traceparent: opened.promise,
    end: (finish: (span: TraceSpan) => void): Promise<unknown> => {
      ended.resolve(finish);
      return done;
    },
  };
};

/**
 * Takes the failed prompt and the provider's error out of the model's
 * context, so the next run of this session doesn't answer them again. The
 * entries stay in the file.
 */
const forgetFailedTurn = (sessionManager: SessionManager): void => {
  const branch = sessionManager.getBranch();
  const prompt = branch.findLast(
    (entry) => entry.type === 'message' && entry.message.role === 'user'
  );
  const failed = branch.findLast(
    (entry) =>
      entry.type === 'message' &&
      entry.message.role === 'assistant' &&
      entry.message.stopReason === 'error'
  );
  for (const entry of [prompt, failed])
    if (entry !== undefined) sessionManager.appendContextEdit(entry.id, null);
};

export const agentPi = ({
  roles,
  openSession,
  sessions,
  effects,
  thread = (_event, wake) => ({ kind: 'wake', id: wake }),
  ended = async () => undefined,
  toolHost,
  extraTools = async () => ({
    tools: [],
    servers: [],
    close: async () => undefined,
  }),
  profile,
  environment,
  after,
  clock,
  guards,
  record,
  wakeId,
  billing,
  started: wakeStarted,
  wakeOver,
  shownInRequest = [],
  notes,
  running,
  trace = passthrough,
  screenDriver,
  ownerRefused,
  processStopped = () => 0,
  status,
  stops,
  calledOff = async () => false,
}: {
  /** A wake runs on `brain`. A job retries on `deep` after two failures. */
  readonly roles: Pick<Roles, 'brain' | 'deep'>;
  /** Where each wake registers its stop as it starts, so it can be called off (`cancelJob`). */
  readonly stops?: Pick<WakeStops, 'register'>;
  /**
   * Whether the job a wake is asked to do was called off already: such a
   * wake ends before its prompt. Asked after its stop is registered, so a
   * cancel never falls between the two.
   */
  readonly calledOff?: (wake: Pick<WakeContext, 'request'>) => Promise<boolean>;
  readonly openSession: OpenSession;
  readonly sessions: Sessions;
  /** Where a run's scripts record their side effects: its session, while it runs. */
  readonly effects?: {
    readonly attach: (wakeId: string, session: SessionManager) => void;
    readonly detach: (wakeId: string) => void;
  };
  /**
   * Which session a wake runs in: its own by default (`wake/<wakeId>`), or
   * a job's, which every run of the job continues.
   */
  readonly thread?: (
    event: EventContext,
    wakeId: string
  ) => { readonly kind: SessionKind; readonly id: string };
  /** Told once a run has left its session: its transcript can be copied and committed, and the run recorded. */
  readonly ended?: (run: RunEnded) => Promise<void>;
  /** Starts the wake's tool host, under the sandbox, with the environment its commands get. */
  readonly toolHost: (
    environment: Readonly<Record<string, string>>
  ) => ToolHost;
  /** The computer's desktop tools for one wake, if it has them. */
  readonly extraTools?: () => Promise<ExtraTools>;
  /** Chooses how a wake is run from the event that led to it. */
  readonly profile: (event: EventContext) => Profile;
  /** The whole environment the tool host's commands get. An undefined value is a variable they must not have. */
  readonly environment: () => Promise<
    Readonly<Record<string, string | undefined>>
  >;
  /** Calls `run` after this long, unless the returned function is called first. */
  readonly after: (milliseconds: number, run: () => void) => () => void;
  readonly clock: Pick<Clock, 'now'>;
  readonly guards: readonly Guard[];
  /** Receives a line when a wake starts and one when it ends, for the log and the ledger. */
  readonly record: (entry: object) => Promise<void>;
  /** A fresh UUIDv7 for each wake: its session's id, its scripts' calls carry it, and its span records it. */
  readonly wakeId: () => string;
  /**
   * How the harness knows the wake (`billing.ts`): told when it finished,
   * however it ended.
   */
  readonly billing: Billing;
  /** Told each wake's id as it starts, with its event (`wakes.ts`). */
  readonly started?: (event: EventContext, id: string) => void;
  /** Told when a wake is over, however it ended. */
  readonly wakeOver?: (wakeId: string) => void;
  /** Events whose request already shows their data (a reply's messages), so it isn't sent twice. */
  readonly shownInRequest?: readonly string[];
  readonly trace?: Trace;
  /** Who drives the computer's screen: a desktop call runs only while the agent does, and its span records who drove. */
  readonly screenDriver: () => Promise<ScreenDriver>;
  /** A desktop call was refused because the owner drives (`desktopActions`' `ownerRefused`). */
  readonly ownerRefused?: () => Promise<void>;
  /** How many times this process was stopped so far (`processStops`), so a desktop call the process was stopped during says so. */
  readonly processStopped?: () => number;
  /** Told as each wake starts and ends, and of its tool calls, for the status line. */
  readonly status: WakeStatus;
  /**
   * A running wake's notes (a message about its job, a change to its
   * computer), as one text, each taken once: shown to it with the result of
   * its next tool call. Undefined when there are none.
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
  // fails this one.
  const notesFor = (id: string, span: TraceSpan): Promise<string | undefined> =>
    notes(id).catch((error: unknown) => {
      // The tool call goes on; the notes wait for the next one.
      span.set(
        'agent.note.error',
        error instanceof Error ? error.name : 'unknown'
      );
      return undefined;
    });
  const wakeOnce = async (
    { request, systemPrompt, event, state }: WakeContext,
    id: string,
    span: TraceSpan
  ): Promise<Woke> => {
    const started = clock.now();
    const { budgetUsd, timeoutMs, cwd, maxTurns } = profile(event);
    span.set('agent.brain', 'pi');
    span.set('gen_ai.operation.name', 'invoke_agent');
    const where = thread(event, id);
    // The brain's until the session shows whether a job's run goes deep.
    let role: 'brain' | 'deep' = 'brain';
    let { model, thinking }: { model: ModelChoice; thinking: Thinking } =
      roles.brain;
    span.set('gen_ai.conversation.id', where.id);
    span.set('agent.session.kind', where.kind);
    const parent = span.traceparent();
    const env = Object.fromEntries(
      Object.entries({
        ...(await environment()),
        // A `bin/agent` the wake's shell runs joins the wake's trace.
        ...(parent === undefined ? {} : { [traceparentVariable]: parent }),
      }).flatMap(([name, value]) =>
        value === undefined ? [] : [[name, value]]
      )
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
    const [runScript, describe] = capabilityTools(state, id, span);
    let toolMasked = 0;
    let host: ToolHost | undefined;
    let extra: ExtraTools | undefined;
    let sessionManager: SessionManager | undefined;

    let costUsd = 0;
    let turns = 0;
    // Input excludes what was read from or written to the cache, as each provider reports it.
    const tokens = { input: 0, cached: 0, cacheWrite: 0, output: 0 };
    let stopped: 'budget' | 'turns' | 'timeout' | 'cancelled' | undefined;
    let session: AgentSession | undefined;
    const stop = (why: 'budget' | 'turns' | 'timeout' | 'cancelled') => {
      stopped ??= why;
      void session?.abort();
    };
    const turnSpans = new Map<number, ReturnType<typeof openSpan>>();
    let currentTurn: ReturnType<typeof openSpan> | undefined;
    const toolSpans = new Map<string, ReturnType<typeof openSpan>>();
    const refused = new Set<string>();

    const hooks: ExtensionFactory = (pi) => {
      // The only check before a tool runs: a guard's refusal or a desktop
      // call while a person drives the screen. Nothing waits for an answer.
      pi.on('tool_call', async (call) => {
        const shown = guardCall(call.toolName, call.input, cwd);
        const reason = await gate.check({
          id: call.toolCallId,
          tool: shown.tool,
          input: shown.input,
          cwd,
        });
        if (reason === undefined) {
          status.tool(id, shown.tool, shown.input);
          return undefined;
        }
        refused.add(call.toolCallId);
        return { block: true, reason };
      });
      // What other tools print (a shell, the desktop's accessibility tree)
      // reaches the model and the session with its secrets masked. A
      // file's content isn't: the model writes it back, or copies it into
      // an edit. A script's result is masked where it runs. Notes for the
      // wake (a message about its job) come after any result.
      pi.on('tool_result', async ({ toolName, content }) => {
        let count = 0;
        const clean = unmaskedTools.includes(toolName)
          ? content
          : content.map((block) => {
              if (block.type !== 'text') return block;
              const masked = maskSecrets(block.text);
              count += masked.count;
              return { ...block, text: masked.value };
            });
        if (count > 0) {
          toolMasked += count;
          span.set(toolMaskedAttribute, toolMasked);
        }
        const noted = await notesFor(id, span);
        if (count === 0 && noted === undefined) return undefined;
        return {
          content:
            noted === undefined
              ? clean
              : [...clean, { type: 'text' as const, text: noted }],
        };
      });
      pi.on('turn_start', ({ turnIndex }) => {
        currentTurn = openSpan(
          trace,
          `chat ${modelName(model)}`,
          span.traceparent()
        );
        turnSpans.set(turnIndex, currentTurn);
      });
      // The provider's gateway span joins this turn's, and the gateway knows the main loop.
      pi.on('before_provider_headers', async ({ headers }) => {
        headers[mainLoopHeader.name] = mainLoopHeader.value;
        headers[wakeHeader] = id;
        const traceparent = await currentTurn?.traceparent;
        if (traceparent !== undefined) headers.traceparent = traceparent;
      });
      pi.on('message_end', ({ message }) => {
        if (message.role !== 'assistant') return undefined;
        turns += 1;
        costUsd += message.usage.cost.total;
        tokens.input += message.usage.input;
        tokens.cached += message.usage.cacheRead;
        tokens.cacheWrite += message.usage.cacheWrite;
        tokens.output += message.usage.output;
        void currentTurn?.end((turn) => {
          turn.set('gen_ai.provider.name', message.provider);
          turn.set('gen_ai.request.model', model.id);
          turn.set(
            'gen_ai.response.model',
            message.responseModel ?? message.model
          );
          turn.set('gen_ai.response.finish_reasons', message.stopReason);
          turn.set('gen_ai.usage.input_tokens', message.usage.input);
          turn.set('gen_ai.usage.output_tokens', message.usage.output);
          turn.set(
            'gen_ai.usage.cache_read.input_tokens',
            message.usage.cacheRead
          );
          turn.set(
            'gen_ai.usage.cache_creation.input_tokens',
            message.usage.cacheWrite
          );
          turn.set('agent.cost_usd', message.usage.cost.total);
          if (message.stopReason === 'error') turn.fail?.('provider_error');
        });
        currentTurn = undefined;
        if (costUsd >= budgetUsd) stop('budget');
        else if (maxTurns !== undefined && turns >= maxTurns) {
          const terminal =
            message.stopReason === 'error' ||
            message.stopReason === 'aborted' ||
            (message.stopReason === 'stop' &&
              !message.content.some((part) => part.type === 'toolCall'));
          // Block Pi's retries and compaction without replacing the final outcome.
          if (terminal) void session?.abort();
          else stop('turns');
        }
        return undefined;
      });
      pi.on('tool_execution_start', ({ toolCallId, toolName }) => {
        const opened = openSpan(
          trace,
          `execute_tool ${toolName}`,
          span.traceparent()
        );
        toolSpans.set(toolCallId, opened);
      });
      pi.on('tool_execution_end', ({ toolCallId, toolName, isError }) => {
        const outcome = refused.has(toolCallId)
          ? 'refused'
          : stopped !== undefined
            ? 'interrupted'
            : isError
              ? 'error'
              : 'ok';
        if (outcome !== 'refused')
          gate.finish(
            toolCallId,
            outcome === 'interrupted' ? 'interrupted' : outcome
          );
        void toolSpans.get(toolCallId)?.end((tool) => {
          tool.set('gen_ai.tool.name', toolName);
          tool.set('gen_ai.tool.call.id', toolCallId);
          tool.set('agent.tool.outcome', outcome);
          if (outcome === 'error') tool.fail?.('tool_error');
        });
        toolSpans.delete(toolCallId);
      });
    };

    let finished: Outcome | undefined;
    const cancel = after(timeoutMs, () => stop('timeout'));
    // Called off (a job cancelled): Pi's abort ends the turn and the tool
    // calls in flight see the session abort. Registered first, then checked:
    // a cancel saved before the stop was there is seen here, and the wake
    // ends before its prompt.
    const unregister = stops?.register(id, () => stop('cancelled'));
    try {
      if (await calledOff({ request })) stop('cancelled');
      sessionManager = sessions.open(where.kind, where.id);
      // A run that continues a session first answers what the last run left
      // unanswered, and marks where it starts.
      for (const cut of dangling(sessionManager.getBranch()))
        sessionManager.appendMessage({
          role: 'toolResult',
          toolCallId: cut.toolCallId,
          toolName: cut.toolName,
          content: [{ type: 'text', text: cut.text }],
          isError: true,
          timestamp: started.epochMilliseconds,
        });
      const entries = sessionManager.getEntries();
      const runs = entries.filter(
        (entry) => entry.type === 'custom' && entry.customType === wakeEntry
      ).length;
      // A run that ended without an end entry was cut off or threw.
      const doneRuns = entries.filter(
        (entry) =>
          entry.type === 'custom' &&
          entry.customType === endEntry &&
          ranTo(entry.data) === 'done'
      ).length;
      role = wakeRole({
        job: where.kind === 'job',
        failedRuns: runs - doneRuns,
      });
      ({ model, thinking } = roles[role]);
      span.set('agent.role', role);
      span.set('agent.model', modelName(model));
      span.set('agent.thinking', thinking);
      const wakeEntryId = sessionManager.appendCustomEntry(wakeEntry, {
        event: event.name,
        wakeId: id,
        run: runs + 1,
        traceparent: span.traceparent() ?? null,
      });
      sessionManager.appendLabelChange(wakeEntryId, `run-${runs + 1}`);
      effects?.attach(id, sessionManager);
      host = toolHost(env);
      extra = await extraTools();
      span.set(desktopStatusAttribute, desktopStatus(extra.servers));
      const tools: readonly ToolDefinition[] = [
        piTool(runScript),
        piTool(describe),
        ...hostToolDefinitions(cwd, host),
        ...extra.tools,
      ];
      session = await openSession({
        cwd,
        systemPrompt,
        model,
        thinking,
        sessionManager,
        tools,
        hooks,
      });
      await record(startedEntry(event, where.id));
      // A limit reached while the session opened ends the wake before its prompt.
      if (stopped === undefined)
        await session.prompt(wakePrompt(request, event, shownInRequest));
      const last = lastAssistant(session);
      const outcome: Outcome =
        stopped !== undefined
          ? { kind: stopped }
          : last === undefined
            ? { kind: 'no_reply' }
            : last.stopReason === 'error'
              ? {
                  kind: 'provider_error',
                  error: last.errorMessage ?? 'the provider failed',
                }
              : { kind: 'done', reply: replyText(last) };
      finished = outcome;
      if (outcome.kind === 'provider_error') forgetFailedTurn(sessionManager);
      span.set('agent.cost_usd', costUsd);
      span.set('agent.turns', turns);
      span.set('agent.tokens.input', tokens.input);
      span.set('agent.tokens.cached', tokens.cached);
      span.set('agent.tokens.cache_write', tokens.cacheWrite);
      span.set('agent.tokens.output', tokens.output);
      if (outcome.kind !== 'done' && outcome.kind !== 'cancelled')
        span.fail?.(outcome.kind);
      sessionManager.appendCustomEntry(endEntry, {
        wakeId: id,
        outcome: outcome.kind,
        costUsd,
        turns,
        ms: clock.now().since(started).total('milliseconds'),
      });
      await record(
        endedEntry(event, {
          sessionId: where.id,
          result: outcome.kind === 'done' ? 'success' : outcome.kind,
          costUsd,
          turns,
          ms: clock.now().since(started).total('milliseconds'),
        })
      );
      return (
        match(outcome)
          .with({ kind: 'done' }, ({ reply }) => ({
            kind: 'done' as const,
            reply,
          }))
          .with({ kind: 'budget' }, () => ({
            kind: 'failed' as const,
            error: `stopped at the run's budget of $${budgetUsd}`,
          }))
          .with({ kind: 'turns' }, () => ({
            kind: 'failed' as const,
            error: `stopped at the run's ${maxTurns} turns`,
          }))
          .with({ kind: 'timeout' }, () => ({
            kind: 'failed' as const,
            error: `timed out after ${timeoutMs}ms`,
          }))
          // Muppet's wake has no kind for it: a failure nothing reads as one.
          .with({ kind: 'cancelled' }, () => ({
            kind: 'failed' as const,
            error: cancelledError,
          }))
          .with({ kind: 'provider_error' }, ({ error }) => ({
            kind: 'failed' as const,
            error: `provider_error: ${error}`,
          }))
          .with({ kind: 'no_reply' }, () => ({
            kind: 'failed' as const,
            error: 'session ended without a reply',
          }))
          .exhaustive()
      );
    } catch (error) {
      // What it spent before it failed still counts toward the day.
      await record(
        endedEntry(event, {
          sessionId: id,
          result: 'error',
          costUsd,
          turns,
          ms: clock.now().since(started).total('milliseconds'),
        })
      );
      throw error;
    } finally {
      cancel();
      unregister?.();
      // Cleaning up never turns a finished wake into a failed one: each
      // step's failure is marked on the span and the rest still run.
      const quietly = async (step: string, work: () => unknown) => {
        try {
          await work();
        } catch {
          span.set(`agent.cleanup.${step}`, 'failed');
        }
      };
      await quietly('session', () => session?.dispose());
      effects?.detach(id);
      if (sessionManager !== undefined)
        await quietly('release', () => sessions.release(where.kind, where.id));
      await quietly('tool_host', () => host?.close());
      await quietly('extra_tools', () => extra?.close());
      for (const turn of turnSpans.values())
        void turn.end((left) => left.set('agent.turn.outcome', 'abandoned'));
      for (const tool of toolSpans.values())
        void tool.end((left) => left.set('agent.tool.outcome', 'abandoned'));
      await quietly('desktop_spans', () => gate.settle());
      // `00-<trace id>-<span id>-<flags>`.
      const traceId = span.traceparent()?.split('-')[1];
      await quietly('ended', () =>
        ended({
          wakeId: id,
          event: event.name,
          session: where,
          ...(where.kind === 'job' ? { jobId: where.id } : {}),
          ...match(finished)
            .with(undefined, () => ({
              outcome: 'failed' as const,
              reason: 'error' as const,
            }))
            .with({ kind: 'done' }, () => ({ outcome: 'done' as const }))
            .with({ kind: 'timeout' }, () => ({
              outcome: 'timed_out' as const,
            }))
            .with({ kind: 'cancelled' }, () => ({
              outcome: 'cancelled' as const,
            }))
            .with(
              { kind: 'budget' },
              { kind: 'turns' },
              { kind: 'provider_error' },
              { kind: 'no_reply' },
              ({ kind }) => ({
                outcome: 'failed' as const,
                reason: kind,
              })
            )
            .exhaustive(),
          costUsd,
          turns,
          startedAt: started.toString(),
          endedAt: clock.now().toString(),
          ...(traceId === undefined ? {} : { traceId }),
        })
      );
    }
  };
  return spannedWakes({
    trace,
    wakeId,
    billing,
    started: wakeStarted,
    ended: wakeOver,
    run: toldStatus(status, async (wake, id, span) => {
      await running.started(wake, id);
      try {
        return await wakeOnce(wake, id, span);
      } finally {
        await running.ended(id);
      }
    }),
  });
};
