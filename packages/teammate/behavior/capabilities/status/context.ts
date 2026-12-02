/**
 * The status line's ports. In the agent's own process: the board its wakes
 * and scripts tell, the relay route scripts tell it through
 * (`/local/status/signal`), and the publisher, which talks to the harness
 * (`POST {brain}/status`) and the status model
 * (`POST {brain}/anthropic/v1/messages`) with the agent's Macro key. In a
 * script's process: `signal` posts to that route, and nothing else runs.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import { z } from 'zod';
import type { Finished } from '../../agent/budget.ts';
import { scriptToolName, type WakeStatus } from '../../agent/claude.ts';
import { desktopAction } from '../../agent/computer.ts';
import type { TraceSpan } from '../../agent/trace.ts';
import { type AgentSide, type Base, macroKey } from '../../context/index.ts';
import { keyHeader } from '../../context/relay.ts';
import { Conversation } from '../chat/entry.ts';
import type { JobStore } from '../jobs/store.ts';
import { wakeVariable } from '../secrets/config.ts';
import { upcoming } from './compose.ts';
import {
  type Completion,
  type Publisher,
  publisher,
  recordError,
  type Watching,
} from './publisher.ts';
import {
  type Board,
  board as makeBoard,
  RelayedSignal,
  type StatusSignal,
  toolSignals,
} from './signals.ts';

export type { StatusSignal } from './signals.ts';

/** What every part of the agent tells the status line through: `context.status`. */
export type StatusPorts = {
  /** Tells the line what the agent is doing. Quick, never throws, never waits. */
  readonly signal: (signal: StatusSignal) => void;
  /** The running job ended (the agent's process only). */
  readonly jobEnded: () => void;
  /** Starts keeping the line in Macro, once per process; a no-op in a script's. */
  readonly publish: () => void;
  /** The agent is stopping: the idle line goes up, waiting a few seconds at most. */
  readonly stopping: () => Promise<void>;
};

/** The relay route a script's signals go to: `/local/status/signal`. */
export const routeName = 'status';
const signalPath = 'signal';
const traceparentHeader = 'traceparent';
/** How many of the waking conversation's messages the line is written from. */
const shownMessages = 3;
/** Neither the harness nor the model may hold a round up for long. */
const requestTimeoutMs = 10_000;

const signalSpan = 'status.signal';
/** How long a stop waits for the idle line to go up. */
const stopTimeoutMs = 2_000;

/** What the publisher needs from the rest of the agent. */
export type StatusNeeds = {
  readonly schedules: Pick<Schedules, 'list'>;
  readonly jobs: Pick<JobStore, 'list'>;
  /** The agent's function names: what scripts are said to use, and what no line may name. */
  readonly catalog: () => readonly string[];
  /** Whether a schedule is the agent's own machinery, never shown as next. */
  readonly internal: (name: string) => boolean;
  /** Records a model call's cost on the budget ledger. */
  readonly spend: (entry: Finished) => Promise<void>;
};

const WatchingSchema: z.ZodType<Watching> = z.object({
  watched: z.boolean(),
  screen: z.boolean(),
  dm: z.boolean(),
});

const MessagesAnswer = z.object({
  content: z.array(z.object({ type: z.string(), text: z.string().optional() })),
  usage: z.object({ input_tokens: z.number(), output_tokens: z.number() }),
});

/** The last few messages of the conversation a reply wake answers, their text only. */
export const conversationMessages = (payload: unknown): readonly string[] => {
  const parsed = Conversation.safeParse(payload);
  return parsed.success
    ? parsed.data.messages.slice(-shownMessages).map(({ text }) => text)
    : [];
};

/**
 * Every credential's value, which no line may carry. One that can't be read
 * fails the round (it keeps its line), never lets a line holding it through.
 */
export const credentialValues = async (
  credentials: Pick<Base['credentials'], 'names' | 'get'>
): Promise<readonly string[]> =>
  Promise.all((await credentials.names()).map((name) => credentials.get(name)));

/** Records a signal's span: its kind and where it went, never what it says. */
const recordSignal = (
  span: TraceSpan,
  signal: StatusSignal,
  via: 'local' | 'relay'
): void => {
  span.set('status.signal_kind', signal.kind);
  span.set('status.via', via);
};

type Made = {
  readonly ports: StatusPorts;
  readonly wake: WakeStatus;
  /** Gives the agent's process what its publisher needs, once the behavior is built. */
  readonly need: (needs: StatusNeeds) => void;
};

const agentSide = (base: Base, { serve, brain }: AgentSide): Made => {
  let needs: StatusNeeds | undefined;
  let running: Publisher | undefined;
  const board: Board = makeBoard({
    now: () => base.clock.now(),
    changed: () => running?.kick(),
  });
  const tell = (
    signal: StatusSignal,
    wake: string | undefined,
    via: 'local' | 'relay',
    parent?: string
  ): void => {
    const attached = board.signal(signal, wake);
    // Only the tracer itself failing reaches the catch: there is no span to
    // record that on, and a signal never throws at its sender.
    void base
      .trace(
        signalSpan,
        async (span) => {
          recordSignal(span, signal, via);
          span.set('status.attached', attached);
          if (wake !== undefined) span.set('agent.wake_id', wake);
        },
        parent
      )
      .catch(() => undefined);
  };
  serve(routeName, signalRoute(tell));
  const authorized = async (span: TraceSpan) => {
    const traceparent = span.traceparent();
    return {
      authorization: `Bearer ${await base.credentials.get(macroKey)}`,
      'content-type': 'application/json',
      ...(traceparent === undefined
        ? {}
        : { [traceparentHeader]: traceparent }),
    };
  };
  /** A POST to a brain route, its HTTP status on `span`; anything but 2xx throws. */
  const postBrain = async (
    span: TraceSpan,
    path: string,
    body: object,
    headers: Readonly<Record<string, string>> = {}
  ): Promise<unknown> => {
    const response = await fetch(`${await brain()}/${path}`, {
      method: 'POST',
      headers: { ...(await authorized(span)), ...headers },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(requestTimeoutMs),
    });
    span.set('http.response.status_code', response.status);
    if (!response.ok) throw new Error(`${path} answered ${response.status}`);
    return response.json();
  };
  const start = (given: StatusNeeds): Publisher =>
    publisher({
      board,
      now: () => base.clock.now(),
      after: (milliseconds, run) => {
        const timer = setTimeout(run, milliseconds);
        timer.unref();
        return () => clearTimeout(timer);
      },
      post: async (body, span) =>
        WatchingSchema.parse(await postBrain(span, 'status', body)),
      complete: async (
        { model, system, user, maxTokens },
        span
      ): Promise<Completion> => {
        const answer = MessagesAnswer.parse(
          await postBrain(
            span,
            'anthropic/v1/messages',
            {
              model,
              max_tokens: maxTokens,
              system,
              messages: [{ role: 'user', content: user }],
            },
            { 'anthropic-version': '2023-06-01' }
          )
        );
        return {
          text: answer.content
            .flatMap(({ type, text }) =>
              type === 'text' && text !== undefined ? [text] : []
            )
            .join(''),
          inputTokens: answer.usage.input_tokens,
          outputTokens: answer.usage.output_tokens,
        };
      },
      secrets: () => credentialValues(base.credentials),
      toolNames: given.catalog,
      upcoming: async () =>
        upcoming({
          schedules: await given.schedules.list(),
          digests: (await given.jobs.list()).digests,
          internal: given.internal,
        }),
      spend: given.spend,
      trace: base.trace,
      timeZone: base.config.timeZone,
    });
  return {
    need: (given) => {
      needs = given;
    },
    ports: {
      signal: (signal) => tell(signal, undefined, 'local'),
      jobEnded: () => board.jobEnded(),
      publish: () => {
        if (needs === undefined) return;
        running ??= start(needs);
        running.kick();
      },
      stopping: async () => {
        if (running === undefined) return;
        // Bounded: a stop never waits on the harness for long.
        let timer: ReturnType<typeof setTimeout> | undefined;
        await Promise.race([
          running.stop(),
          new Promise<void>((resolve) => {
            timer = setTimeout(resolve, stopTimeoutMs);
          }),
        ]);
        clearTimeout(timer);
      },
    },
    wake: {
      started: (id, event, request) =>
        board.started(id, {
          event: event.name,
          request,
          messages: conversationMessages(event.payload),
        }),
      tool: (id, tool, input) => {
        for (const signal of toolSignals({
          tool,
          input,
          catalog: needs?.catalog() ?? [],
          desktopAction,
          scriptTool: scriptToolName,
        }))
          tell(signal, id, 'local');
      },
      ended: (id) => board.ended(id),
    },
  };
};

/**
 * The agent's side of `/local/status/signal`: a script's signal, parsed,
 * goes on the board under the wake it names, joined to the script's trace.
 */
export const signalRoute =
  (
    tell: (
      signal: StatusSignal,
      wake: string | undefined,
      via: 'relay',
      parent?: string
    ) => void
  ) =>
  async (request: Request): Promise<Response> => {
    const path = new URL(request.url).pathname.split('/').slice(3).join('/');
    if (path !== signalPath || request.method !== 'POST')
      return new Response('no such status route\n', { status: 404 });
    const parsed = RelayedSignal.safeParse(
      await request.json().catch(() => undefined)
    );
    if (!parsed.success)
      return new Response('not a status signal\n', { status: 400 });
    tell(
      parsed.data.signal,
      parsed.data.wake,
      'relay',
      request.headers.get(traceparentHeader) ?? undefined
    );
    return new Response(null, { status: 204 });
  };

/**
 * A script's side: sends each signal to the agent's process over the
 * relay, fire and forget, one after another so they arrive in the order
 * they were given (a solve's end never overtakes its start). One that
 * fails is dropped; with no wake to name, nothing is sent.
 */
export const signalClient = ({
  relay,
  send,
  wake,
  trace,
}: {
  readonly relay: Base['relay'];
  readonly send: (request: Request) => Promise<Response>;
  /** The wake the script runs in (`MUPPET_WAKE_ID`). */
  readonly wake: string | undefined;
  readonly trace: Base['trace'];
}): ((signal: StatusSignal) => Promise<void>) => {
  // `trace` doesn't mark a span failed when its body throws, so a failed
  // send is recorded on the span here and dropped. Only the tracer itself
  // failing reaches the outer catch, with no span to record it on.
  const one = (signal: StatusSignal, wake: string): Promise<void> =>
    trace(signalSpan, async (span) => {
      recordSignal(span, signal, 'relay');
      try {
        const { url, token } = await relay();
        const parent = span.traceparent();
        const response = await send(
          new Request(`${url}/local/${routeName}/${signalPath}`, {
            method: 'POST',
            headers: {
              'content-type': 'application/json',
              [keyHeader]: token,
              ...(parent === undefined ? {} : { [traceparentHeader]: parent }),
            },
            body: JSON.stringify({ signal, wake }),
            signal: AbortSignal.timeout(requestTimeoutMs),
          })
        );
        span.set('http.response.status_code', response.status);
      } catch (error) {
        recordError(span, error);
        span.fail?.('send_failed');
      }
    }).catch(() => undefined);
  let queue: Promise<void> = Promise.resolve();
  return (signal) => {
    if (wake === undefined) return queue;
    queue = queue.then(() => one(signal, wake));
    return queue;
  };
};

/** A script's process: each signal goes to the agent's process over the relay. */
const scriptSide = (base: Base, wake: string | undefined): Made => {
  const send = signalClient({
    relay: base.relay,
    send: (request) => fetch(request),
    wake,
    trace: base.trace,
  });
  return {
    need: () => undefined,
    ports: {
      signal: (signal) => {
        void send(signal);
      },
      jobEnded: () => undefined,
      publish: () => undefined,
      stopping: async () => undefined,
    },
    wake: {
      started: () => undefined,
      tool: () => undefined,
      ended: () => undefined,
    },
  };
};

/** One set per context: the agent's process keeps one board and one publisher. */
const made = new WeakMap<Base, Made>();

const statusOf = (base: Base): Made => {
  const known = made.get(base);
  if (known !== undefined) return known;
  const built =
    base.side.kind === 'agent'
      ? agentSide(base, base.side)
      : scriptSide(base, process.env[wakeVariable]);
  made.set(base, built);
  return built;
};

/** What the agent's wakes tell the line: given to the agent (`index.ts`). */
export const wakeStatus = (base: Base): WakeStatus => statusOf(base).wake;

/** What the status line adds to the agent's context. */
export const statusContext = (base: Base, needs: StatusNeeds) => {
  const status = statusOf(base);
  status.need(needs);
  return behavior<Base>().decorate({ status: status.ports });
};

export type StatusContext = ContextOf<ReturnType<typeof statusContext>>;
