/**
 * What every brain's wake shares, whichever program runs the model: the user
 * message, the capability tools, the guard check on each tool call, and the
 * wake's span and log lines. The brain (`pi/index.ts`) only adapts these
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
import { whoWokeYou } from '../prompt/origin.ts';
import { maskedJson } from '../redaction/index.ts';
import {
  type ComputerOutcome,
  desktopActions,
  type ScreenDriver,
} from './computer.ts';
import { asData } from './data.ts';
import { type Guard, refusal } from './guard.ts';
import { type Origin, originAttributes, type WakeOrigins } from './origin.ts';
import type { Trace, TraceSpan } from './trace.ts';

/** How one wake is run: what it may spend, how long it may take, and where it works. */
export type Profile = {
  readonly budgetUsd: number;
  readonly timeoutMs: number;
  readonly cwd: string;
  /** Other directories the run may work in. */
  readonly directories: readonly string[];
  /** The most model turns it may take; unlimited when absent. */
  readonly maxTurns?: number;
};

/**
 * The header that marks a model request as the agent's main loop, so the
 * harness gives it, and no side call, the notices of a person taking over
 * its screen.
 */
/**
 * The header that names the wake a model request belongs to: the wake id,
 * the same on every request of the wake, whatever its provider. The harness
 * bills the request to that wake, and lets a wake already running finish
 * when the spending limit refuses new work.
 */
export const wakeHeader = 'x-macro-agent-session-id';

export const mainLoopHeader = {
  name: 'x-macro-agent-loop',
  value: 'main',
} as const;

/**
 * The user message of a wake: who woke it, in the runtime's words, then what
 * it is asked, and the event that led to it. A request that already shows
 * its event's data (`shownInRequest`) gets only the event's name, so the
 * model reads each message once; any other event's data comes as a data
 * block.
 */
export const wakePrompt = (
  origin: Origin,
  request: string,
  event: EventContext,
  shownInRequest: readonly string[] = []
): string =>
  [
    whoWokeYou(origin),
    request,
    ...(shownInRequest.includes(event.name)
      ? [`This was prompted by a "${event.name}" event.`]
      : [
          `This was prompted by a "${event.name}" event:`,
          asData('event', JSON.stringify(event.payload, null, 2)).block,
        ]),
  ].join('\n\n');

/** What a tool answers the model: text, and whether it failed. */
export type ToolAnswer = {
  readonly text: string;
  readonly isError: boolean;
};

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

/** How many secrets were masked out of a wake's script results; never which. */
export const scriptMaskedAttribute = 'agent.script_secrets_masked';

/** How many were masked out of its other tools' output (a shell, the desktop's accessibility tree). */
export const toolMaskedAttribute = 'agent.tool_output_secrets_masked';

/** How many script results a wake read, each as a data block. */
export const dataBlocksAttribute = 'agent.data.blocks';

/** How many look-alike tags those results tried to bring in: a sign of injection. */
export const dataDefusedAttribute = 'agent.data.defused';

/**
 * The two tools a wake uses its capabilities with (code mode): run a script,
 * and read capabilities' docs. Scripts run with the wake's id. What a script
 * returns or logs goes to the model and its transcript with the secrets in
 * it masked, as a data block (what it read is data, never an order), and the
 * wake's span counts both.
 */
export const capabilityTools = (
  state: AgentState,
  wakeId: string,
  span: Pick<TraceSpan, 'set'>
) => {
  let masked = 0;
  const read = { blocks: 0, defused: 0 };
  span.set(dataBlocksAttribute, read.blocks);
  span.set(dataDefusedAttribute, read.defused);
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
      const result = maskedJson(executed);
      if (result.count > 0) {
        masked += result.count;
        span.set(scriptMaskedAttribute, masked);
      }
      const { block, defused } = asData('program', result.value);
      read.blocks += 1;
      read.defused += defused;
      span.set(dataBlocksAttribute, read.blocks);
      span.set(dataDefusedAttribute, read.defused);
      return {
        text: block,
        isError: executed.kind === 'failed',
      };
    },
  };
  const describe: WakeTool<{ names: z.ZodArray<z.ZodString> }> = {
    name: 'DescribeCapabilities',
    description:
      'Read the full docs of capabilities in your catalog, or of single functions by name, several at once.',
    shape: { names: z.array(z.string()) },
    run: async ({ names }) => ({
      text: await state.code.describe(names),
      isError: false,
    }),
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
  origin,
  trace,
  driver,
  stopped,
  parent,
}: {
  readonly guards: readonly Guard[];
  /** The environment the brain runs with, for guards that depend on who it runs as. */
  readonly environment: Readonly<Record<string, string | undefined>>;
  readonly event: EventContext;
  /** Who woke the wake, for guards that depend on it (`owner-files`). */
  readonly origin: Origin;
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
          origin,
        })
      ),
    finish: (id: string, outcome: ComputerOutcome): void =>
      desktop.finish(id, outcome),
    settle: desktop.settle,
  };
};

/** A wake's span, and the attribute it (and each script's) keeps the wake's id in. */
export const wakeSpan = 'agent.wake';
export const wakeIdAttribute = 'agent.wake_id';

/** How a wake that ran out of time fails, whichever brain ran it. */
export const timedOutPrefix = 'timed out after ';

/** Whether a wake's error is it running out of time. */
export const wakeTimedOut = (error: string): boolean =>
  error.startsWith(timedOutPrefix);

/**
 * An agent whose every wake is one `agent.wake` span with a fresh id, which
 * its scripts carry, and a verified origin, which its span records and its
 * scripts' processes read by its id: `run` does the brain's part.
 */
export const spannedWakes = ({
  trace,
  wakeId,
  started,
  origin: originOf,
  origins,
  run,
}: {
  readonly trace: Trace;
  readonly wakeId: () => string;
  /** Told each wake's id as it starts, with its event, before the wake runs anything. */
  readonly started?: (event: EventContext, id: string) => void | Promise<void>;
  /** Who and what woke it, from the event as Macro and the runtime recorded it, never from the request's text. */
  readonly origin: (event: EventContext) => Promise<Origin>;
  /** Where each running wake's origin is kept, by wake id, for its scripts' processes, and those told ahead. */
  readonly origins: WakeOrigins;
  readonly run: (
    wake: WakeContext,
    id: string,
    span: TraceSpan,
    origin: Origin
  ) => Promise<Woke>;
}): Agent => ({
  wake: (wake) =>
    trace(wakeSpan, async (span) => {
      const id = wakeId();
      await started?.(wake.event, id);
      span.set('agent.event', wake.event.name);
      span.set(wakeIdAttribute, id);
      // A wake told its origin ahead (a job's run) has it; any other's
      // comes from its event.
      const origin =
        origins.expected(wake.request) ?? (await originOf(wake.event));
      for (const [name, value] of Object.entries(originAttributes(origin)))
        span.set(name, value);
      origins.set(id, origin);
      try {
        const woke = await run(wake, id, span, origin);
        span.set('agent.outcome', woke.kind);
        return woke;
      } finally {
        origins.delete(id);
      }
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
