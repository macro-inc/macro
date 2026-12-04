import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
} from 'solid-js';
import { nextPlanned, type PlannedSpan } from '../core/planned-days';

// A timer waits at most a day: a longer delay overflows and fires at once.
const LONGEST_WAIT_MS = 24 * 60 * 60 * 1000;

/**
 * The next planned session that hasn't ended, read again as each one ends so
 * it moves on to the one after.
 */
export function createNextPlanned<T extends PlannedSpan>(
  sessions: Accessor<readonly T[]>
): Accessor<T | undefined> {
  const [tick, setTick] = createSignal(0);
  const next = createMemo(() => {
    tick();
    return nextPlanned(sessions(), new Date());
  });
  createEffect(() => {
    // Every tick waits again: after a wait cut to a day the next session is
    // still the same one, so the memo alone would not start another.
    tick();
    const session = next();
    if (!session) return;
    const wait = Date.parse(session.endsAt) - Date.now();
    const timer = setTimeout(
      () => setTick((count) => count + 1),
      Math.min(Math.max(wait, 0), LONGEST_WAIT_MS)
    );
    onCleanup(() => clearTimeout(timer));
  });
  return next;
}
