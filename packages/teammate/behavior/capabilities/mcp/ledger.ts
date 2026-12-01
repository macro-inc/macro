/**
 * How many connected-app calls a wake, and an owner's day, have made: a
 * ledger on disk (one JSON Lines file per day, appended to and never
 * rewritten, as the budget's is), so every script of a wake, each in a
 * process of its own, counts against the same caps, and a restart forgets
 * nothing. A call is counted when it is sent, whatever it answers.
 *
 * Two scripts checking at once can both pass the last place under a cap,
 * so a cap can be passed by the calls in flight; it is a bound on a
 * runaway loop, not an exact meter.
 */
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { type Disk, jsonLine, parseLines } from '../../context/disk.ts';
import type { McpCaps } from './config.ts';

/** One call sent, in the ledger: when, and in which wake. Nothing about what it did. */
export const Counted = z.object({ at: z.string(), wake: z.string() });
export type Counted = z.infer<typeof Counted>;

export type CallLedger = {
  readonly add: (day: Temporal.PlainDate, call: Counted) => Promise<void>;
  /** The calls of that day: all of them, and those of `wake`. */
  readonly count: (
    day: Temporal.PlainDate,
    wake: string
  ) => Promise<{ readonly day: number; readonly wake: number }>;
};

const dayFile = (day: Temporal.PlainDate): string => `${day.toString()}.jsonl`;

/** The ledger as files in `directory`. */
export const fileCallLedger = ({
  disk,
  join,
  directory,
}: {
  readonly disk: Pick<Disk, 'read' | 'append'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
}): CallLedger => {
  const read = async (day: Temporal.PlainDate) =>
    parseLines(Counted, await disk.read(join(directory, dayFile(day))));
  return {
    add: (day, call) =>
      disk.append(join(directory, dayFile(day)), jsonLine(call)),
    count: async (day, wake) => {
      const [today, yesterday] = await Promise.all([
        read(day),
        // A wake that started before midnight keeps counting what it did then.
        read(day.subtract({ days: 1 })),
      ]);
      const ofWake = (calls: readonly Counted[]) =>
        calls.filter((call) => call.wake === wake).length;
      return { day: today.length, wake: ofWake(today) + ofWake(yesterday) };
    },
  };
};

/** The owner's calendar day at `now`. */
export const ownersDay = (
  now: Temporal.Instant,
  timeZone: string
): Temporal.PlainDate => now.toZonedDateTimeISO(timeZone).toPlainDate();

/** Why one more call would pass a cap, or undefined if it wouldn't. */
export const capReached = (
  counts: { readonly day: number; readonly wake: number },
  caps: McpCaps,
  timeZone: string
): string | undefined => {
  if (counts.wake >= caps.perWake)
    return `This wake has made ${counts.wake} connected-app calls, its cap (mcpCallsPerWake in agent.json). Finish with what you have, or hand the rest to a later task.`;
  if (counts.day >= caps.perDay)
    return `Today has had ${counts.day} connected-app calls, the daily cap (mcpCallsPerDay in agent.json). No more until midnight (${timeZone}); tell your owner if this needs more.`;
  return undefined;
};

/** Counts one call sent now. */
export const counted = (now: Temporal.Instant, wake: string): Counted => ({
  at: isoText(now),
  wake,
});
