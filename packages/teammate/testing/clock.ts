import type { Clock } from '@macro-inc/muppet/utilities/time';

export type FixedClock = Clock & {
  /** Moves time forward. */
  readonly advance: (milliseconds: number) => void;
};

/** A clock that only moves when told to. Sleeping moves it. */
export const fixedClock = (start: string): FixedClock => {
  let now = Temporal.Instant.from(start);
  const advance = (milliseconds: number): void => {
    now = now.add({ milliseconds });
  };
  return {
    now: () => now,
    sleep: async (milliseconds) => advance(milliseconds),
    advance,
  };
};

export const day = 24 * 60 * 60 * 1000;
