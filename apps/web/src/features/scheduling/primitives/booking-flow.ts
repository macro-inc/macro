import { fireAndForget } from '@core/util/fireAndForget';
import { sleep } from '@core/util/sleep';
import { createSignal, onCleanup } from 'solid-js';
import { BookingRejectedError, TimeTakenError } from '../core/booking-error';
import type { BookingReceipt, BookingRequest } from '../core/types';

export type BookingSource = {
  slots: (
    profile: string,
    event: string,
    date: string,
    timeZone: string
  ) => Promise<{ startsAt: string; endsAt: string }[]>;
  book: (
    profile: string,
    event: string,
    request: BookingRequest
  ) => Promise<BookingReceipt>;
};

type PendingBooking = { eventId: string; request: BookingRequest };

type Slot = { startsAt: string; endsAt: string };

type Day = { eventId: string; date: string; timeZone: string };

/** The chosen day's times: none chosen, being read, read, or not readable. */
type DayTimes =
  | { status: 'none' }
  | { status: 'loading' }
  | { status: 'ready'; slots: Slot[] }
  | { status: 'failed' };

/**
 * How a booking sent without a definite answer is being finished: resent
 * automatically, resent for long enough to say so, or out of automatic
 * resends and waiting for the visitor to try again.
 */
export type FinishState = 'resending' | 'slow' | 'paused';

/**
 * Waits before each automatic resend. Every resend that reaches the server
 * before a booking exists spends the link's shared public booking budget, so
 * the resends stop after these and wait for the visitor.
 */
const RESEND_DELAYS_MS = [1000, 2000, 4000, 8000, 15000, 15000];
/** Unanswered resends before the visitor is told it is taking longer. */
const SLOW_AFTER_RESENDS = 4;

/**
 * What went wrong with a booking, for the page to say: refused, or refused
 * because the time is no longer free, which sends the visitor back to the
 * day's times.
 */
export type BookingFlowError = 'rejected' | 'taken';

export function createBookingFlow(source: BookingSource, profileId: string) {
  const [times, setTimes] = createSignal<DayTimes>({ status: 'none' });
  const [submitting, setSubmitting] = createSignal(false);
  // A booking sent without a definite answer (the connection dropped, or the
  // server failed) may already be reserved, so only that same request is sent
  // again until the server answers it.
  const [finishState, setFinishState] = createSignal<FinishState>();
  const finishing = () => finishState() !== undefined;
  let pending: PendingBooking | undefined;
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const [error, setError] = createSignal<BookingFlowError>();
  const [selected, setSelected] = createSignal<string>();
  const [receipt, setReceipt] = createSignal<BookingReceipt>();
  let generation = 0;
  let requestId = crypto.randomUUID();
  let day: Day | undefined;
  const load = async (chosen: Day) => {
    const current = ++generation;
    setTimes({ status: 'loading' });
    try {
      const slots = await source.slots(
        profileId,
        chosen.eventId,
        chosen.date,
        chosen.timeZone
      );
      if (current === generation) setTimes({ status: 'ready', slots });
    } catch {
      if (current === generation) setTimes({ status: 'failed' });
    }
  };
  const chooseDate = async (
    eventId: string,
    date: string,
    timeZone: string
  ) => {
    if (submitting() || finishing()) return;
    setSelected(undefined);
    setError(undefined);
    requestId = crypto.randomUUID();
    day = { eventId, date, timeZone };
    await load(day);
  };
  /**
   * Send the held request once. `settled` when the answer is final, `held`
   * when an automatic resend was refused: an earlier send of the request may
   * still be reserving, so only the visitor's own Try again settles a refusal.
   * `unanswered` otherwise.
   */
  const send = async (
    held: PendingBooking,
    automatic: boolean
  ): Promise<'settled' | 'held' | 'unanswered'> => {
    try {
      const answer = await source.book(profileId, held.eventId, held.request);
      // A page already closed takes no visitor anywhere; the booking stands.
      if (!disposed) setReceipt(answer);
    } catch (error) {
      const taken = error instanceof TimeTakenError;
      if (!taken && !(error instanceof BookingRejectedError))
        return 'unanswered';
      if (automatic) return 'held';
      setError(taken ? 'taken' : 'rejected');
      // The time is gone: back to the day's times, read again without it.
      if (taken) {
        setSelected(undefined);
        requestId = crypto.randomUUID();
        if (day && !disposed) fireAndForget(load(day), 'scheduling');
      }
    }
    pending = undefined;
    setFinishState(undefined);
    return 'settled';
  };
  const finish = async (held: PendingBooking) => {
    setFinishState('resending');
    for (const [resend, delay] of RESEND_DELAYS_MS.entries()) {
      await sleep(delay);
      if (disposed) return;
      const answer = await send(held, true);
      if (answer === 'settled') return;
      if (answer === 'held') break;
      if (resend + 1 >= SLOW_AFTER_RESENDS) setFinishState('slow');
    }
    setFinishState('paused');
  };
  const submit = async (
    eventId: string,
    details: Omit<BookingRequest, 'startsAt' | 'requestId'>
  ) => {
    const startsAt = selected();
    if (!startsAt || submitting()) return;
    if (finishing() && finishState() !== 'paused') return;
    pending ??= { eventId, request: { ...details, startsAt, requestId } };
    const held = pending;
    if (finishing()) setFinishState('resending');
    setSubmitting(true);
    setError(undefined);
    const answer = await send(held, false);
    setSubmitting(false);
    if (answer === 'unanswered') await finish(held);
  };
  return {
    reset: () => {
      if (submitting() || finishing()) return;
      generation++;
      day = undefined;
      setTimes({ status: 'none' });
      setSelected(undefined);
      setReceipt(undefined);
      setError(undefined);
      requestId = crypto.randomUUID();
    },
    slots: (): Slot[] => {
      const current = times();
      return current.status === 'ready' ? current.slots : [];
    },
    loading: () => times().status === 'loading',
    timesFailed: () => times().status === 'failed',
    submitting,
    finishing,
    finishState,
    error,
    selected,
    receipt,
    chooseDate,
    submit,
    select: (start: string) => {
      if (submitting() || finishing()) return;
      setSelected(start);
      if (error() === 'taken') setError(undefined);
      requestId = crypto.randomUUID();
    },
    back: () => {
      if (!submitting() && !finishing()) setSelected(undefined);
    },
  };
}
