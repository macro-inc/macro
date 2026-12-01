/**
 * What every brain's wake shares, whichever program runs the model: the user
 * message, the capability tools, the guard check on each tool call, and the
 * wake's span and log lines. A brain (`claude.ts`, `pi.ts`) only adapts these
 * to its own wire.
 */
import type {
  Agent,
  AgentState,
  EventContext,
  WakeContext,
  Woke,
} from '@macro-inc/muppet/core/agent';
import { z } from 'zod';
import {
  type ComputerOutcome,
  desktopActions,
  type ScreenDriver,
} from './computer.ts';
import { type ToolContent, toolContent } from './content.ts';
import { type Guard, refusal } from './guard.ts';
import type { Trace, TraceSpan } from './trace.ts';

/**
 * The name of the agent's own tools' MCP server under Claude Code, which no
 * server it is given may take; guards see the agent's own tools as
 * `mcp__<it>__<tool>` under every brain.
 */
export const capabilityServer = 'agent';

/** How one wake is run: what it may spend, how long it may take, and where it works. */
export type Profile = {
  readonly budgetUsd: number;
  readonly timeoutMs: number;
  readonly cwd: string;
  /** Other directories the run may work in. */
  readonly directories: readonly string[];
};

/**
 * The header that marks a model request as the agent's main loop, so the
 * harness gives it, and no side call, the notices of a person taking over
 * its screen.
 */
export const mainLoopHeader = {
  name: 'x-macro-agent-loop',
  value: 'main',
} as const;

/**
 * The user message of a wake: what it is asked, and the event that led to
 * it. A request that already shows its event's data (`shownInRequest`) gets
 * only the event's name, so the model reads each message once.
 */
export const wakePrompt = (
  request: string,
  event: EventContext,
  shownInRequest: readonly string[] = []
): string =>
  shownInRequest.includes(event.name)
    ? [request, `This was prompted by a "${event.name}" event.`].join('\n\n')
    : [
        request,
        `This was prompted by a "${event.name}" event:`,
        JSON.stringify(event.payload, null, 2),
      ].join('\n\n');

/**
 * What a tool answers the model: its content (text, then any images a
 * capability showed, `content.ts`), and whether it failed. Every brain's
 * tool result takes these blocks as they are.
 */
export type ToolAnswer = {
  readonly content: readonly ToolContent[];
  readonly isError: boolean;
};

/** A tool answer that is only text. */
const textAnswer = (text: string, isError = false): ToolAnswer => ({
  content: [{ type: 'text', text }],
  isError,
});

/** A tool answer's text, its images left out (a failure's message). */
export const answerText = ({ content }: ToolAnswer): string =>
  content
    .flatMap((block) => (block.type === 'text' ? [block.text] : []))
    .join('\n');

/** A tool of the agent's own, described once for every brain. */
export type WakeTool<Shape extends z.ZodRawShape> = {
  readonly name: string;
  readonly description: string;
  readonly shape: Shape;
  /** `invocationId` is the brain's id of this tool call, when it gives one. */
  readonly run: (
    input: z.infer<z.ZodObject<Shape>>,
    invocationId?: string
  ) => Promise<ToolAnswer>;
};

/**
 * The two tools a wake uses its capabilities with (code mode): run a script,
 * and read capabilities' docs. Scripts run with the wake's id.
 */
export const capabilityTools = (state: AgentState, wakeId: string) => {
  const runScript: WakeTool<{ source: z.ZodString }> = {
    name: 'RunCapabilityScript',
    description:
      'Type-check a TypeScript module that exports `async function main({ context, log })`, then run it with your context, and get back what main returned and everything it passed to log, or the type errors that kept it from running. Use it to use your capabilities.',
    shape: { source: z.string() },
    run: async ({ source }, invocationId) => {
      const executed = await state.code.execute(source, {
        wakeId,
        ...(invocationId === undefined ? {} : { invocationId }),
      });
      return {
        content: toolContent(executed),
        isError: executed.kind === 'failed',
      };
    },
  };
  const describe: WakeTool<{ names: z.ZodArray<z.ZodString> }> = {
    name: 'DescribeCapabilities',
    description:
      'Read the full docs of capabilities in your catalog, or of single functions by name, several at once.',
    shape: { names: z.array(z.string()) },
    run: async ({ names }) => textAnswer(await state.code.describe(names)),
  };
  return [runScript, describe] as const;
};

/**
 * Holds each tool call of one wake to the guards, and spans its desktop
 * actions: `check` before a call runs (a refusal's text, or undefined to let
 * it run), `finish` when it ends, and `settle` when the wake ends.
 */
export const toolGate = ({
  guards,
  environment,
  event,
  trace,
  driver,
  stopped,
  parent,
}: {
  readonly guards: readonly Guard[];
  /** The environment the brain runs with, for guards that depend on who it runs as. */
  readonly environment: Readonly<Record<string, string | undefined>>;
  readonly event: EventContext;
  readonly trace: Trace;
  readonly driver: () => Promise<ScreenDriver>;
  /** How many times this process was stopped so far (`processStops`). */
  readonly stopped?: () => number;
  /** The wake span's `traceparent`. */
  readonly parent: string | undefined;
}) => {
  const desktop = desktopActions({ trace, driver, stopped, parent });
  return {
    /** Why a call is refused (a guard, or someone else driving the screen), or undefined to let it run. */
    check: (call: {
      readonly id: string;
      readonly tool: string;
      readonly input: unknown;
      readonly cwd: string;
    }): Promise<string | undefined> =>
      desktop.start(
        call.id,
        call.tool,
        refusal(guards, {
          tool: call.tool,
          input: call.input,
          cwd: call.cwd,
          environment,
          event,
        })
      ),
    finish: (id: string, outcome: ComputerOutcome): void =>
      desktop.finish(id, outcome),
    settle: desktop.settle,
  };
};

const wakeSpan = 'agent.wake';

/**
 * An agent whose every wake is one `agent.wake` span with a fresh id, which
 * its scripts carry: `run` does the brain's part.
 */
export const spannedWakes = ({
  trace,
  wakeId,
  started,
  run,
}: {
  readonly trace: Trace;
  readonly wakeId: () => string;
  /** Told each wake's id as it starts, with its event. */
  readonly started?: (event: EventContext, id: string) => void;
  readonly run: (
    wake: WakeContext,
    id: string,
    span: TraceSpan
  ) => Promise<Woke>;
}): Agent => ({
  wake: (wake) =>
    trace(wakeSpan, async (span) => {
      const id = wakeId();
      started?.(wake.event, id);
      span.set('agent.event', wake.event.name);
      span.set('agent.wake_id', id);
      const woke = await run(wake, id, span);
      span.set('agent.outcome', woke.kind);
      return woke;
    }),
});

/** The log line of a wake that started, with the brain's session id. */
export const startedEntry = (event: EventContext, sessionId: string) => ({
  event: event.name,
  phase: 'start',
  session_id: sessionId,
});

/** The log line of a wake that ended, which the ledger (`budget.ts` `recordSpend`) reads its cost from. */
export const endedEntry = (
  event: EventContext,
  ended: {
    readonly sessionId: string | undefined;
    readonly result: string;
    readonly costUsd?: number;
    readonly turns?: number;
    readonly ms: number;
  }
) => ({
  event: event.name,
  session_id: ended.sessionId,
  result: ended.result,
  ...(ended.costUsd === undefined ? {} : { cost_usd: ended.costUsd }),
  ...(ended.turns === undefined ? {} : { turns: ended.turns }),
  ms: ended.ms,
});
