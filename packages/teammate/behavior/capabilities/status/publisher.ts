/**
 * Keeps the agent's status line in Macro: one publisher in the agent's own
 * process. Each change on the board, and every 15 s while a wake runs, is
 * one round: it tells the harness the line (or asks who watches), and only
 * when someone watches, the signals changed, and the last model line is 5 s
 * old does it ask a small model for a better one. Rounds never overlap: a
 * change during one runs another after it.
 */
import type { Trace, TraceSpan } from '../../agent/claude.ts';
import {
  checkLine,
  composeGapMs,
  costUsd,
  decide,
  idleLine,
  maxTokens,
  refreshMs,
  statusFacts,
  statusModel,
  statusSystem,
  structuredLine,
  type Upcoming,
} from './compose.ts';
import type { Board } from './signals.ts';

export type LineKind = 'working' | 'idle';

/** What the harness says of who watches (`POST /brain/status`). */
export type Watching = {
  readonly watched: boolean;
  readonly screen: boolean;
  readonly dm: boolean;
};

/** A model's answer: its text, and what it used. */
export type Completion = {
  readonly text: string;
  readonly inputTokens: number;
  readonly outputTokens: number;
};

export type PublisherPorts = {
  readonly board: Pick<Board, 'view'>;
  readonly now: () => Temporal.Instant;
  /** Calls `run` after this long, unless the returned function is called first. */
  readonly after: (milliseconds: number, run: () => void) => () => void;
  /** `POST /brain/status`: `line: null` only asks who watches. */
  readonly post: (body: {
    readonly line: string | null;
    readonly kind: LineKind;
    /** The round's span, for the harness's to join. */
    readonly traceparent?: string;
  }) => Promise<Watching>;
  /** One Messages call to the status model. */
  readonly complete: (request: {
    readonly model: string;
    readonly system: string;
    readonly user: string;
    readonly maxTokens: number;
    readonly traceparent?: string;
  }) => Promise<Completion>;
  /** The agent's credential values, which no line may carry. */
  readonly secrets: () => Promise<readonly string[]>;
  /** The agent's function names, which no line may carry. */
  readonly toolNames: () => Iterable<string>;
  /** Queued jobs and the owner's schedules, for the idle line. */
  readonly upcoming: () => Promise<readonly Upcoming[]>;
  /** Records a model call's cost on the budget ledger (`recordSpend`). */
  readonly spend: (entry: object) => Promise<void>;
  readonly trace: Trace;
  readonly timeZone: string;
};

/** How a round ended, for its span. */
export type Outcome =
  | 'sent'
  | 'fallback'
  | 'unwatched'
  | 'debounced'
  | 'unchanged'
  | 'idle'
  | 'failed';

/** The event the ledger files the status model's spend under. */
export const spendEvent = 'status';

const publishSpan = 'status.publish';
const composeSpan = 'status.compose';

export type Publisher = {
  /** Something changed: run a round now, or after the running one. */
  readonly kick: () => void;
  /** Resolves once no round is running or waiting, for tests. */
  readonly idle: () => Promise<void>;
};

export const publisher = (ports: PublisherPorts): Publisher => {
  // What the harness was last told, and the revision a working line is of.
  let posted: { readonly line: string; readonly kind: LineKind } | undefined;
  let postedRevision: number | undefined;
  // The last model call: the revision it was for, and when.
  let composedRevision: number | undefined;
  let composedAt: Temporal.Instant | undefined;
  let running: Promise<void> | undefined;
  let again = false;
  let cancelTimer: (() => void) | undefined;

  const guard = async () => ({
    secrets: await ports.secrets(),
    toolNames: [...ports.toolNames()],
  });

  const tell = async (
    span: TraceSpan,
    line: string | null,
    kind: LineKind,
    revision: number | undefined
  ): Promise<Watching> => {
    const parent = span.traceparent();
    const watching = await ports.post({
      line,
      kind,
      ...(parent === undefined ? {} : { traceparent: parent }),
    });
    span.set('status.watched', watching.watched);
    span.set('status.screen', watching.screen);
    span.set('status.dm', watching.dm);
    if (line !== null) {
      posted = { line, kind };
      postedRevision = revision;
    }
    return watching;
  };

  /** A model line for the view, or undefined when the call or its line failed. */
  const compose = (
    view: ReturnType<Board['view']>,
    checks: Awaited<ReturnType<typeof guard>>
  ): Promise<string | undefined> =>
    ports.trace(composeSpan, async (span) => {
      span.set('status.wakes', view.wakes.length);
      span.set(
        'status.signals',
        view.wakes.reduce(
          (count, wake) =>
            count +
            wake.capabilities.length +
            (wake.desktop === undefined ? 0 : 1) +
            (wake.captcha === undefined ? 0 : 1) +
            (wake.subgoal === undefined ? 0 : 1),
          view.job === undefined ? 0 : 1
        )
      );
      span.set('gen_ai.request.model', statusModel);
      let completion: Completion;
      try {
        completion = await ports.complete({
          model: statusModel,
          system: statusSystem,
          user: statusFacts(view, checks.secrets),
          maxTokens,
          ...(span.traceparent() === undefined
            ? {}
            : { traceparent: span.traceparent() }),
        });
      } catch {
        span.set('status.outcome', 'fallback');
        span.set('status.rejected', 'call_failed');
        span.fail?.('call_failed');
        return undefined;
      }
      span.set('gen_ai.usage.input_tokens', completion.inputTokens);
      span.set('gen_ai.usage.output_tokens', completion.outputTokens);
      const cost = costUsd(completion);
      span.set('status.cost_usd', cost);
      await ports
        .spend({ event: spendEvent, cost_usd: cost })
        .catch(() => span.set('status.spend', 'failed'));
      const checked = checkLine(completion.text, checks);
      if (checked.kind === 'rejected') {
        span.set('status.outcome', 'fallback');
        span.set('status.rejected', checked.reason);
        return undefined;
      }
      span.set('status.outcome', 'sent');
      return checked.line;
    });

  type Checks = Awaited<ReturnType<typeof guard>>;
  type View = ReturnType<Board['view']>;

  /** No wake runs: say what is next, once. */
  const idleRound = async (
    span: TraceSpan,
    now: Temporal.Instant,
    checks: Checks
  ): Promise<Outcome> => {
    const line = idleLine(await ports.upcoming(), now, ports.timeZone, checks);
    composedRevision = undefined;
    if (posted?.kind === 'idle' && posted.line === line) return 'unchanged';
    await tell(span, line, 'idle', undefined);
    return 'idle';
  };

  /** A wake runs: keep the line up, and write a new one when it pays. Returns the outcome and when to look again. */
  const workingRound = async (
    span: TraceSpan,
    view: View,
    now: Temporal.Instant,
    checks: Checks
  ): Promise<{ readonly outcome: Outcome; readonly nextMs: number }> => {
    const fallback = structuredLine(view, checks);
    // A working line of this revision stands; one of an older revision
    // stays up while who watches is asked, unless there is none yet.
    const shown = posted?.kind === 'working' ? posted.line : undefined;
    const current =
      shown === undefined
        ? fallback
        : postedRevision === view.revision
          ? shown
          : null;
    const watching = await tell(span, current, 'working', view.revision);
    const sinceComposedMs =
      composedAt === undefined
        ? undefined
        : now.since(composedAt).total('milliseconds');
    const decision = decide({
      changed: composedRevision !== view.revision,
      watched: watching.watched,
      sinceComposedMs,
    });
    if (decision === 'unwatched') {
      if (current === null)
        await tell(span, fallback, 'working', view.revision);
      return { outcome: 'unwatched', nextMs: refreshMs };
    }
    if (decision === 'unchanged')
      return { outcome: 'unchanged', nextMs: refreshMs };
    if (decision === 'debounced')
      return {
        outcome: 'debounced',
        nextMs: composeGapMs - (sinceComposedMs ?? 0),
      };
    composedRevision = view.revision;
    composedAt = now;
    const composed = await compose(view, checks);
    const line = composed ?? fallback;
    if (line !== posted?.line || postedRevision !== view.revision)
      await tell(span, line, 'working', view.revision);
    return {
      outcome: composed === undefined ? 'fallback' : 'sent',
      nextMs: refreshMs,
    };
  };

  /** One round; returns when the next one is due by itself, if at all. */
  const round = (): Promise<number | undefined> =>
    ports.trace(publishSpan, async (span) => {
      const view = ports.board.view();
      const now = ports.now();
      span.set('status.wakes', view.wakes.length);
      const outcome = (value: Outcome): void => {
        span.set('status.outcome', value);
        if (value === 'failed') span.fail?.('post_failed');
      };
      try {
        const checks = await guard();
        if (view.wakes.length === 0) {
          outcome(await idleRound(span, now, checks));
          return undefined;
        }
        const worked = await workingRound(span, view, now, checks);
        outcome(worked.outcome);
        return worked.nextMs;
      } catch {
        outcome('failed');
        return view.wakes.length === 0 ? undefined : refreshMs;
      }
    });

  const kick = (): void => {
    if (running !== undefined) {
      again = true;
      return;
    }
    cancelTimer?.();
    cancelTimer = undefined;
    running = (async () => {
      let next: number | undefined;
      do {
        again = false;
        next = await round().catch(() => refreshMs);
      } while (again);
      if (next !== undefined)
        cancelTimer = ports.after(Math.max(0, next), () => {
          cancelTimer = undefined;
          kick();
        });
    })().finally(() => {
      running = undefined;
      // A change that came after the last round looked, but before this ended.
      if (again) kick();
    });
  };

  return {
    kick,
    idle: async () => {
      while (running !== undefined) await running;
    },
  };
};
