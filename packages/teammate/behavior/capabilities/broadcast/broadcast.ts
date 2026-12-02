/**
 * Broadcasts from Macro staff, and the one decision about each: a pure
 * `decide` that takes the teammate's state and one delivery and returns the
 * new state and the notices to wake for. Delivery is at least once and in
 * `seq` order, so `lastSeq` is the fence: anything at or below it was handled
 * already, and a replayed old stop never undoes a newer resume. A notice
 * stays in `pending` until its wake has run (`read`), so neither a restart
 * nor a stop that lands before its wake starts loses it.
 */
import { z } from 'zod';
import { fill } from '../../prompt/fill.ts';
import noticeText from './notice.md' with { type: 'text' };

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

/** A notice to wake for: what its wake's event carries. */
export const Notice = z.object({
  id: z.string(),
  seq: z.number().int(),
  text: z.string(),
  sentAt: z.string(),
});
export type Notice = z.infer<typeof Notice>;

export const BroadcastState = z.object({
  /** The highest `seq` handled. */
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
export type Outcome = 'replayed' | 'stopped' | 'resumed' | 'kept' | 'woken';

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
});

export const decide = (state: BroadcastState, delivery: Delivery): Decision => {
  if (delivery.seq <= state.lastSeq)
    return { state, wake: [], outcome: 'replayed' };
  const lastSeq = delivery.seq;
  switch (delivery.kind) {
    case 'stop':
      return {
        state: { ...state, lastSeq, stopped: true },
        wake: [],
        outcome: 'stopped',
      };
    case 'resume':
      return {
        state: { ...state, lastSeq, stopped: false },
        wake: state.pending,
        outcome: 'resumed',
      };
    case 'notice': {
      const notice = noticeOf(delivery);
      const next = {
        ...state,
        lastSeq,
        pending: [...state.pending, notice],
      };
      // A notice during a stop is read once the teammate may work again.
      return state.stopped
        ? { state: next, wake: [], outcome: 'kept' }
        : { state: next, wake: [notice], outcome: 'woken' };
    }
  }
};

/** The state once a notice's wake has run: it is no longer pending. */
export const read = (state: BroadcastState, id: string): BroadcastState =>
  state.pending.some((notice) => notice.id === id)
    ? {
        ...state,
        pending: state.pending.filter((notice) => notice.id !== id),
      }
    : state;

/** What to wake at boot: what was pending when the last process ended, unless stopped. */
export const atBoot = (state: BroadcastState): readonly Notice[] =>
  state.stopped ? [] : state.pending;

/** The request a notice wakes the agent with. */
export const noticeRequest = ({ text, sentAt }: Notice): string =>
  fill(noticeText, { text, sentAt });
