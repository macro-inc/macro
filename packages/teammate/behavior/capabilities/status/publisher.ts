/**
 * Keeps the agent's status line in Macro: one publisher in the agent's own
 * process. Each change on the board, and every 15 s while a wake runs, is
 * one round: it tells the harness the line (or asks who watches), and only
 * when someone watches, the signals changed, and the last model line is 5 s
 * old does it ask a small model for a better one. Rounds never overlap: a
 * change during one runs another after it.
 */
import type { Finished } from '../../agent/budget.ts';
import type { Trace, TraceSpan } from '../../agent/claude.ts';
import {
  checkLine,
  composeGapMs,
  costUsd,
  decide,
  idleLine,
  idleRefreshMs,
  maxTokens,
  refreshMs,
  statusFacts,
  statusModel,
  statusSystem,
  structuredLine,
  type Upcoming,
} from './compose.ts';
import type { Board } from './signals.ts';

/** Copied from the harness's `TeamAgentActivityKind`. */
export type LineKind = 'working' | 'idle';

/** What the harness says of who watches: copied from its `POST /brain/status` reply. */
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
  /**
   * `POST /brain/status`: `line: null` only asks who watches. `span` is the
   * round's: the call records its HTTP status there and joins its trace.
   * Throws when the harness didn't take it.
   */
  readonly post: (
    body: { readonly line: string | null; readonly kind: LineKind },
    span: TraceSpan
  ) => Promise<Watching>;
  /** One Messages call to the status model, recorded on `span` like `post`. */
  readonly complete: (
    request: {
      readonly model: string;
      readonly system: string;
      readonly user: string;
      readonly maxTokens: number;
    },
    span: TraceSpan
  ) => Promise<Completion>;
  /** The agent's credential values, which no line may carry. */
  readonly secrets: () => Promise<readonly string[]>;
  /** The agent's function names, which no line may carry. */
  readonly toolNames: () => Iterable<string>;
  /** Queued jobs and the owner's schedules, for the idle line. */
  readonly upcoming: () => Promise<readonly Upcoming[]>;
  /** Records a model call's cost on the budget ledger (`recordSpend`). */
  readonly spend: (entry: Finished) => Promise<void>;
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
  /**
   * The agent is stopping: no more rounds, and the idle line goes up, so
   * a line saying it works doesn't outlive it. Best effort: the caller
   * bounds how long it waits.
   */
  readonly stop: () => Promise<void>;
  /** Resolves once no round is running or waiting, for tests. */
  readonly idle: () => Promise<void>;
};

/** Records why a step failed: the error's type and message, never a line. */
const recordError = (span: TraceSpan, error: unknown): void => {
  span.set('error.type', error instanceof Error ? error.name : typeof error);
  span.set(
    'error.message',
    error instanceof Error ? error.message : String(error)
  );
};

export const publisher = (ports: PublisherPorts): Publisher => {
  // What the harness was last told, and the revision a working line is of.
  let posted: { readonly line: string; readonly kind: LineKind } | undefined;
  let postedRevision: number | undefined;
  // The last decided line (the model's, or the structured one when the
  // model's failed): the revision it is for, and when the model was asked.
  // Kept so a line whose post failed goes up on the next round without
  // asking the model again.
  let composed:
    | { readonly revision: number; readonly line: string }
    | undefined;
  let composedAt: Temporal.Instant | undefined;
  let running: Promise<void> | undefined;
  let again = false;
  let stopped = false;
  let cancelTimer: (() => void) | undefined;

  const guard = async () => ({
    secrets: await ports.secrets(),
    toolNames: [...ports.toolNames()],
  });
  type Checks = Awaited<ReturnType<typeof guard>>;
  type View = ReturnType<Board['view']>;

  /** Thrown past a round when the harness didn't take a post, so its span says which step failed. */
  let postFailed = false;

  const tell = async (
    span: TraceSpan,
    line: string | null,
    kind: LineKind,
    revision: number | undefined
  ): Promise<Watching> => {
    // A round that was running when the agent began to stop never puts a
    // working line back over the idle one.
    if (stopped && kind === 'working')
      throw new Error('the status line has stopped');
    let watching: Watching;
    try {
      watching = await ports.post({ line, kind }, span);
    } catch (error) {
      postFailed = true;
      throw error;
    }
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
  const compose = (view: View, checks: Checks): Promise<string | undefined> =>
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
        completion = await ports.complete(
          {
            model: statusModel,
            system: statusSystem,
            user: statusFacts(view, checks.secrets),
            maxTokens,
          },
          span
        );
      } catch (error) {
        recordError(span, error);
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

  /** The idle line, posted only when it differs from what is up. */
  const idleRound = async (
    span: TraceSpan,
    now: Temporal.Instant,
    checks: Checks
  ): Promise<Outcome> => {
    const line = idleLine(await ports.upcoming(), now, ports.timeZone, checks);
    composed = undefined;
    if (posted?.kind === 'idle' && posted.line === line) return 'unchanged';
    await tell(span, line, 'idle', undefined);
    return 'idle';
  };

  /**
   * What to post as a round starts: a working line of this revision stands,
   * and so does one decided for it whose post failed. One of an older
   * revision stays up (only who watches is asked: null), unless there is
   * none yet, when the structured line goes up.
   */
  const currentLine = (revision: number, fallback: string): string | null => {
    const shown = posted?.kind === 'working' ? posted.line : undefined;
    if (shown !== undefined && postedRevision === revision) return shown;
    if (composed?.revision === revision) return composed.line;
    return shown === undefined ? fallback : null;
  };

  /** A wake runs: keep the line up, and write a new one when it pays. Returns the outcome and when to look again. */
  const workingRound = async (
    span: TraceSpan,
    view: View,
    now: Temporal.Instant,
    checks: Checks
  ): Promise<{ readonly outcome: Outcome; readonly nextMs: number }> => {
    const fallback = structuredLine(view, checks);
    const current = currentLine(view.revision, fallback);
    const watching = await tell(span, current, 'working', view.revision);
    const sinceComposedMs =
      composedAt === undefined
        ? undefined
        : now.since(composedAt).total('milliseconds');
    const decision = decide({
      changed: composed?.revision !== view.revision,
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
    composedAt = now;
    const written = await compose(view, checks);
    const line = written ?? fallback;
    composed = { revision: view.revision, line };
    if (line !== posted?.line || postedRevision !== view.revision)
      await tell(span, line, 'working', view.revision);
    return {
      outcome: written === undefined ? 'fallback' : 'sent',
      nextMs: refreshMs,
    };
  };

  /** One round; returns when the next one is due by itself. */
  const round = (): Promise<number> =>
    ports.trace(publishSpan, async (span) => {
      const view = ports.board.view();
      const now = ports.now();
      const idle = view.wakes.length === 0;
      postFailed = false;
      span.set('status.wakes', view.wakes.length);
      try {
        const checks = await guard();
        if (idle) {
          span.set('status.outcome', await idleRound(span, now, checks));
          return idleRefreshMs;
        }
        const worked = await workingRound(span, view, now, checks);
        span.set('status.outcome', worked.outcome);
        return worked.nextMs;
      } catch (error) {
        recordError(span, error);
        span.set('status.outcome', 'failed');
        span.fail?.(postFailed ? 'post_failed' : 'inputs_failed');
        return idle ? idleRefreshMs : refreshMs;
      }
    });

  const kick = (): void => {
    if (stopped) return;
    if (running !== undefined) {
      again = true;
      return;
    }
    cancelTimer?.();
    cancelTimer = undefined;
    running = (async () => {
      let next = refreshMs;
      do {
        again = false;
        next = await round().catch(() => refreshMs);
      } while (again && !stopped);
      if (!stopped)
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
    stop: async () => {
      stopped = true;
      cancelTimer?.();
      cancelTimer = undefined;
      await ports.trace(publishSpan, async (span) => {
        span.set('status.stopping', true);
        try {
          const checks = await guard();
          const line = idleLine(
            await ports.upcoming(),
            ports.now(),
            ports.timeZone,
            checks
          );
          await ports.post({ line, kind: 'idle' }, span);
          span.set('status.outcome', 'idle');
        } catch (error) {
          recordError(span, error);
          span.set('status.outcome', 'failed');
        }
      });
    },
    idle: async () => {
      while (running !== undefined) await running;
    },
  };
};
