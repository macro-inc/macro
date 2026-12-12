import type { MachineDef } from '@macro-inc/machine';

/** Where the pointer was, in pixels down the screen, and when, in ms. */
type PointerSample = { at: number; y: number };

/**
 * A pointer that crosses rows faster than this, in rows a second, holds what
 * the list shows. A deliberate drag crosses up to about 12 rows a second; a
 * quick sweep down the list, 20 or more.
 */
const FAST_ROWS_PER_SECOND = 15;
/** How far back the speed looks, in ms: about three frames. */
const SPEED_WINDOW_MS = 50;
/**
 * How long a hold lasts after the pointer's last fast move, in ms. A pointer
 * that stops sends no move, so this is how soon a stop shows.
 */
export const HOLD_MS = 50;

/**
 * The pointer's speed in rows a second. It counts the distance travelled, so
 * a pointer that turns around is still fast.
 */
export function rowsPerSecond(
  samples: readonly PointerSample[],
  rowHeight: number
): number {
  const newest = samples.at(-1);
  const oldest = samples[0];
  if (!newest || !oldest || newest.at <= oldest.at) return 0;
  const travelled = samples
    .slice(1)
    .reduce((sum, { y }, index) => sum + Math.abs(y - samples[index].y), 0);
  return (travelled / rowHeight / (newest.at - oldest.at)) * 1000;
}

/**
 * Whether a list shows where the pointer is (`following`), or keeps what it
 * showed while the pointer races across its rows (`holding`), until `until`.
 * `samples` are the newest move and those in the `SPEED_WINDOW_MS` before
 * it, with one more before them: a rest before the newest move counts in its
 * speed.
 */
type FastPointerHold =
  | { t: 'following'; samples: PointerSample[] }
  | { t: 'holding'; samples: PointerSample[]; until: number };

export type FastPointerEvent =
  /** `rowHeight` is the height of the row the pointer is on, in pixels. */
  | { t: 'moved'; sample: PointerSample; rowHeight: number }
  /** The hold's time is up: `until` has passed with no fast move. */
  | { t: 'hold-ended' }
  /** The drag ended: the next drag starts with no speed. */
  | { t: 'reset' };

export const FAST_POINTER_START: FastPointerHold = {
  t: 'following',
  samples: [],
};

/** The samples the speed reads once `sample` is added. */
const withSample = (
  samples: readonly PointerSample[],
  sample: PointerSample
) => {
  const all = [...samples, sample];
  const firstInWindow = all.findIndex(
    ({ at }) => at >= sample.at - SPEED_WINDOW_MS
  );
  return all.slice(Math.max(0, firstInWindow - 1));
};

const moved = (state: FastPointerHold, event: FastPointerEvent) => {
  if (event.t === 'reset') return { state: FAST_POINTER_START };
  if (event.t !== 'moved') return undefined;
  const samples = withSample(state.samples, event.sample);
  const isFast =
    rowsPerSecond(samples, event.rowHeight) >= FAST_ROWS_PER_SECOND;
  return {
    state: isFast
      ? { t: 'holding' as const, samples, until: event.sample.at + HOLD_MS }
      : { t: 'following' as const, samples },
  };
};

/**
 * A fast move starts or extends a hold; a slow move ends it at once, and so
 * does `HOLD_MS` with no fast move. The hold's scope owns the timer that
 * sends `hold-ended`.
 */
export const fastPointerHold: MachineDef<FastPointerHold, FastPointerEvent> = {
  following: { on: moved },
  holding: {
    on: (state, event) =>
      event.t === 'hold-ended'
        ? { state: { t: 'following', samples: state.samples } }
        : moved(state, event),
  },
};
