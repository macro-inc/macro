import { match } from 'ts-pattern';
import type { Booking } from './types';

/**
 * A change the visitor made on the receipt whose answer never came back. The
 * server finishes a change even when its caller is gone, so it may still land.
 * `seenAt` is when the receipt last read the booking before the answer was lost.
 */
export type UnansweredChange =
  | { kind: 'cancel'; seenAt: number }
  | { kind: 'move'; startsAt: string; seenAt: number };

/**
 * What the booking says about an unanswered change. It stays in flight until a
 * read made after the answer was lost shows the booking settled.
 */
export type ChangeProgress = 'in-flight' | 'applied' | 'not-applied';

export type ChangeStatus = {
  kind: UnansweredChange['kind'];
  progress: ChangeProgress;
};

export function changeProgress(
  change: UnansweredChange,
  booking: Booking,
  readAt: number
): ChangeProgress {
  if (readAt <= change.seenAt) return 'in-flight';
  if (
    booking.status === 'processing' ||
    (booking.status === 'failed' && !booking.abandonedAt)
  )
    return 'in-flight';
  return match(change)
    .returnType<ChangeProgress>()
    .with({ kind: 'cancel' }, () =>
      booking.status === 'cancelled' ? 'applied' : 'not-applied'
    )
    .with({ kind: 'move' }, (move) =>
      Date.parse(booking.startsAt) === Date.parse(move.startsAt)
        ? 'applied'
        : 'not-applied'
    )
    .exhaustive();
}
