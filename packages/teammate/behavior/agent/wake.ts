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
import { maskedJson } from '../redaction/index.ts';
import {
  type ComputerOutcome,
  desktopActions,
  type ScreenDriver,
} from './computer.ts';
import { liftImages, type ToolContent } from './content.ts';
import { type Guard, refusal } from './guard.ts';
import type { Trace, TraceSpan } from './trace.ts';
import { inWake } from './wakes.ts';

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

/** How many secrets were masked out of a wake's script results; never which. */
export const scriptMaskedAttribute = 'agent.script_secrets_masked';

/** How many were masked out of its other tools' output (a shell, the desktop's accessibility tree). */
export const toolMaskedAttribute = 'agent.tool_output_secrets_masked';

/** The tool a wake runs capability scripts with, by the name the model calls it. */
export const scriptTool = 'RunCapabilityScript';

/**
 * What a wake tells the agent's status line (`capabilities/status`): that
 * it started, each tool call the guards let through, and that it ended.
 * Each is quick and never throws.
 */
export type WakeStatus = {
  readonly started: (id: string, event: EventContext, request: string) => void;
  readonly tool: (id: string, tool: string, input: unknown) => void;
  readonly ended: (id: string) => void;
};

/** A wake's run that tells `status` as it starts and as it ends, however it ends. */
export const toldStatus =
  (
    status: WakeStatus,
    run: (wake: WakeContext, id: string, span: TraceSpan) => Promise<Woke>
  ) =>
  async (wake: WakeContext, id: string, span: TraceSpan): Promise<Woke> => {
    status.started(id, wake.event, wake.request);
    try {
      return await run(wake, id, span);
    } finally {
      status.ended(id);
    }
  };

/**
 * The two tools a wake uses its capabilities with (code mode): run a script,
 * and read capabilities' docs. Scripts run with the wake's id. What a script
 * returns or logs goes to the model and its transcript with the secrets in
 * it masked, and the wake's span counts them.
 */
export const capabilityTools = (
  state: AgentState,
  wakeId: string,
  span: Pick<TraceSpan, 'set'>
) => {
  let masked = 0;
  const runScript: WakeTool<{ source: z.ZodString }> = {
    name: scriptTool,
    description:
      'Type-check a TypeScript module that exports `async function main({ context, log })`, then run it with your context, and get back what main returned and everything it passed to log, or the type errors that kept it from running. Use it to use your capabilities.',
    shape: { source: z.string() },
    run: async ({ source }, invocationId) => {
      const executed = await state.code.execute(source, {
        wakeId,
        ...(invocationId === undefined ? {} : { invocationId }),
      });
      // Images are lifted out first: their base64 is pixels, never masked.
      const { result: lifted, images } = liftImages(executed);
      const result = maskedJson(lifted);
      if (result.count > 0) {
        masked += result.count;
        span.set(scriptMaskedAttribute, masked);
      }
      return {
        content: [{ type: 'text', text: result.value }, ...images],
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
      content: [{ type: 'text', text: await state.code.describe(names) }],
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
  trace,
  driver,
  ownerRefused,
  stopped,
  parent,
}: {
  readonly guards: readonly Guard[];
  /** The environment the brain runs with, for guards that depend on who it runs as. */
  readonly environment: Readonly<Record<string, string | undefined>>;
  readonly event: EventContext;
  readonly trace: Trace;
  readonly driver: () => Promise<ScreenDriver>;
  /** A desktop call was refused because the owner drives (`desktopActions`' `ownerRefused`). */
  readonly ownerRefused?: () => Promise<void>;
  /** How many times this process was stopped so far (`processStops`). */
  readonly stopped?: () => number;
  /** The wake span's `traceparent`. */
  readonly parent: string | undefined;
}) => {
  const desktop = desktopActions({
    trace,
    driver,
    ownerRefused,
    stopped,
    parent,
  });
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

/** A wake's span, and the attribute it (and each script's) keeps the wake's id in. */
export const wakeSpan = 'agent.wake';
export const wakeIdAttribute = 'agent.wake_id';

/** How a wake that ran out of time fails, whichever brain ran it. */
export const timedOutPrefix = 'timed out after ';

/** Whether a wake's error is it running out of time. */
export const wakeTimedOut = (error: string): boolean =>
  error.startsWith(timedOutPrefix);

/**
 * How a wake called off (`WakeStops`, a job cancelled) ends. Muppet's wake
 * has no kind for it, so it ends `failed` with this error, which nothing
 * reads as a fault: the job runner settles the job from the cancel on its
 * digest, never from this.
 */
export const cancelledError = 'cancelled: called off';

/** Whether a wake's error is it being called off. */
export const wakeCancelled = (error: string): boolean =>
  error === cancelledError;

/**
 * The wakes running in the agent's process that can be called off, by wake
 * id: each brain registers its own stop for the wake it runs. A script's
 * process has none; its cancels go to the agent's over the relay.
 */
export type WakeStops = {
  /** As a wake starts: `stop` ends it. Returns the unregister, for when it ends. */
  readonly register: (wakeId: string, stop: () => void) => () => void;
  /** Stops the wake if it is registered here; says whether it was. */
  readonly stop: (wakeId: string) => boolean;
};

export const wakeStops = (): WakeStops => {
  const stops = new Map<string, () => void>();
  return {
    register: (wakeId, stop) => {
      stops.set(wakeId, stop);
      return () => {
        if (stops.get(wakeId) === stop) stops.delete(wakeId);
      };
    },
    stop: (wakeId) => {
      const stop = stops.get(wakeId);
      stop?.();
      return stop !== undefined;
    },
  };
};

/**
 * An agent whose every wake is one `agent.wake` span with a fresh id, which
 * its scripts carry: `run` does the brain's part.
 */
export const spannedWakes = ({
  trace,
  wakeId,
  started,
  ended,
  billing,
  run,
}: {
  readonly trace: Trace;
  readonly wakeId: () => string;
  /**
   * How the harness knows the wake (`billing.ts`): told when it finished,
   * whatever the brain did.
   */
  readonly billing: Billing;
  /** Told each wake's id as it starts, with its event, before the wake runs anything. */
  readonly started?: (event: EventContext, id: string) => void | Promise<void>;
  /** Told when a wake is over, however it ended. */
  readonly ended?: (id: string) => void;
  readonly run: (
    wake: WakeContext,
    id: string,
    span: TraceSpan
  ) => Promise<Woke>;
}): Agent => ({
  wake: (wake) =>
    trace(wakeSpan, (span) => {
      const id = wakeId();
      return inWake(id, async () => {
        span.set('agent.event', wake.event.name);
        span.set(wakeIdAttribute, id);
        try {
          // Inside the try: a `started` that throws still ends the wake.
          await started?.(wake.event, id);
          const woke = await run(wake, id, span);
          span.set('agent.outcome', woke.kind);
          return woke;
        } finally {
          ended?.(id);
          await billing.finish(id);
        }
      });
    }),
});

/** How a brain tells the harness a wake is done (`billing.ts` `finishWake`). */
export type Billing = {
  /** Tell the harness the wake is done; never throws. */
  readonly finish: (wakeId: string) => Promise<void>;
};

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
