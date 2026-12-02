/**
 * Broadcasts from Macro staff, and the pure decisions about them. Whether
 * the teammate is stopped follows the harness's `standing` stop or resume,
 * which every pull reports (`follow`): the harness knows which stop still
 * matches this teammate, and a delivered stop or resume may be old. A
 * notice is decided against the fence (`decide`): delivery is at least once
 * and in `seq` order, so one at or below `lastSeq` was handled already. A
 * notice stays in `pending` until its wake has run (`read`), so neither a
 * restart nor a stop loses it.
 */
import { z } from 'zod';
import { fill } from '../../prompt/fill.ts';
import requestText from './notice-request.md' with { type: 'text' };
import sectionText from './system-notice.md' with { type: 'text' };

/** One delivery as the harness sends it. */
export const Delivery = z.object({
  id: z.string().min(1),
  seq: z.number().int().nonnegative(),
  kind: z.enum(['notice', 'stop', 'resume']),
  /** Empty for a resume. */
  text: z.string(),
  sentAt: z.string(),
  /** The span that sent it at the harness (W3C `traceparent`), so handling it joins that trace. */
  traceparent: z
    .string()
    .regex(/^00-[0-9a-f]{32}-[0-9a-f]{16}-[0-9a-f]{2}$/)
    .optional()
    .catch(undefined),
});
export type Delivery = z.infer<typeof Delivery>;

/** The teammate's standing stop or resume at the harness; null when it was never stopped. */
export const Standing = z
  .object({
    kind: z.enum(['stop', 'resume']),
    seq: z.number().int().nonnegative(),
  })
  .nullable();
export type Standing = z.infer<typeof Standing>;

/** A notice to wake for, as the state keeps it until its wake has run. */
export const Notice = z.object({
  id: z.string(),
  seq: z.number().int(),
  text: z.string(),
  sentAt: z.string(),
  /** How many of its wakes have failed (`failedOnce`). */
  attempts: z.number().int().nonnegative(),
});
export type Notice = z.infer<typeof Notice>;

/**
 * What a notice's wake carries as its event's payload (`macroNoticeEvent`):
 * which notice, never its text. The text reaches the agent only in its
 * system prompt (`noticeSection`), as Macro's instruction, so it is never
 * read as plain text too. The shape #12615 reads.
 */
export const NoticeWake = z.object({ noticeId: z.string() });
export type NoticeWake = z.infer<typeof NoticeWake>;

export const noticeWake = ({ id }: Notice): NoticeWake => ({ noticeId: id });

export const BroadcastState = z.object({
  /** The highest notice `seq` handled. */
  lastSeq: z.number().int().nonnegative(),
  stopped: z.boolean(),
  /** Notices whose wake hasn't run yet, in `seq` order: woken now, at boot, or after the resume. */
  pending: z.array(Notice),
});
export type BroadcastState = z.infer<typeof BroadcastState>;

export const initialState: BroadcastState = {
  lastSeq: 0,
  stopped: false,
  pending: [],
};

/** What handling a delivery did, as a span records it. */
export type Outcome =
  | 'replayed'
  | 'stopped'
  | 'resumed'
  | 'unchanged'
  | 'standing'
  | 'kept'
  | 'woken';

export type Decision = {
  readonly state: BroadcastState;
  /** Notices to wake for, in `seq` order. */
  readonly wake: readonly Notice[];
  readonly outcome: Outcome;
};

const noticeOf = ({ id, seq, text, sentAt }: Delivery): Notice => ({
  id,
  seq,
  text,
  sentAt,
  attempts: 0,
});

/**
 * The state as the harness's standing says: stopped while a stop stands.
 * Going from stopped to not is a resume, which wakes what is pending.
 */
export const follow = (state: BroadcastState, standing: Standing): Decision => {
  const stopped = standing?.kind === 'stop';
  if (stopped === state.stopped)
    return { state, wake: [], outcome: 'unchanged' };
  return stopped
    ? { state: { ...state, stopped }, wake: [], outcome: 'stopped' }
    : {
        state: { ...state, stopped },
        wake: state.pending,
        outcome: 'resumed',
      };
};

/**
 * One delivery. A stop or resume only says the standing changed, which
 * `follow` already applied from the same pull: it is just acknowledged. A
 * notice past the fence is pending until its wake has run, and woken now
 * unless stopped.
 */
export const decide = (state: BroadcastState, delivery: Delivery): Decision => {
  if (delivery.kind !== 'notice')
    return { state, wake: [], outcome: 'standing' };
  if (delivery.seq <= state.lastSeq)
    return { state, wake: [], outcome: 'replayed' };
  const notice = noticeOf(delivery);
  const next = {
    ...state,
    lastSeq: delivery.seq,
    pending: [...state.pending, notice],
  };
  // A notice during a stop is read once the teammate may work again.
  return state.stopped
    ? { state: next, wake: [], outcome: 'kept' }
    : { state: next, wake: [notice], outcome: 'woken' };
};

/** The state once a notice's wake has run: it is no longer pending. */
export const read = (state: BroadcastState, id: string): BroadcastState =>
  state.pending.some((notice) => notice.id === id)
    ? {
        ...state,
        pending: state.pending.filter((notice) => notice.id !== id),
      }
    : state;

/**
 * The state once a notice's wake failed for a reason other than a stop: it
 * stays pending, to be woken at the next boot or resume, until `most`
 * wakes have failed; then it is dropped.
 */
export const failedOnce = (
  state: BroadcastState,
  id: string,
  most: number
): { readonly state: BroadcastState; readonly dropped: boolean } => {
  const notice = state.pending.find((pending) => pending.id === id);
  if (notice === undefined) return { state, dropped: false };
  const attempts = notice.attempts + 1;
  if (attempts >= most) return { state: read(state, id), dropped: true };
  return {
    state: {
      ...state,
      pending: state.pending.map((pending) =>
        pending.id === id ? { ...pending, attempts } : pending
      ),
    },
    dropped: false,
  };
};

/** What to wake at boot: what was pending when the last process ended, unless stopped. */
export const atBoot = (state: BroadcastState): readonly Notice[] =>
  state.stopped ? [] : state.pending;

/** The request a notice wakes the agent with: short, since the notice is in its system prompt. */
export const noticeRequest = (): string => fill(requestText);

/** The notice in its wake's system prompt, as Macro's own instruction. */
export const noticeSection = ({ text, sentAt }: Notice): string =>
  fill(sectionText, { text, sentAt });
