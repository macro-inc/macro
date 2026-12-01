import { match } from 'ts-pattern';
import type { Booking } from './types';

/**
 * A change the visitor made on the receipt whose answer never came back. The
 * server finishes a change even when its caller is gone, so it may still land.
 * `lostAt` is when the answer was lost.
 */
export type UnansweredChange =
  | { kind: 'cancel'; lostAt: number }
  | { kind: 'move'; startsAt: string; lostAt: number };

/**
 * What the booking says about an unanswered change. An unchanged booking keeps
 * it in flight until a read made a settle window after the answer was lost.
 */
export type ChangeProgress = 'in-flight' | 'applied' | 'not-applied';

export type ChangeStatus = {
  kind: UnansweredChange['kind'];
  progress: ChangeProgress;
};

/**
 * How long after a lost answer an unchanged booking may still be about to
 * change: the server checks the booking, and for a move the new time, before
 * it writes anything.
 */
export const CHANGE_SETTLE_MS = 10_000;

export function changeProgress(
  change: UnansweredChange,
  booking: Booking,
  readAt: number
): ChangeProgress {
  if (
    booking.status === 'processing' ||
    (booking.status === 'failed' && !booking.abandonedAt)
  )
    return 'in-flight';
  const applied = match(change)
    .with({ kind: 'cancel' }, () => booking.status === 'cancelled')
    .with(
      { kind: 'move' },
      (move) => Date.parse(booking.startsAt) === Date.parse(move.startsAt)
    )
    .exhaustive();
  if (applied) return 'applied';
  return readAt >= change.lostAt + CHANGE_SETTLE_MS
    ? 'not-applied'
    : 'in-flight';
}
