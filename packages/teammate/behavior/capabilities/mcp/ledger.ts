/**
 * How many connected-app calls a wake, and an owner's day, have made: a
 * ledger on disk (one JSON Lines file per day, appended to and never
 * rewritten, as the budget's is), so a restart forgets nothing. A call is
 * counted when it is sent, whatever it answers.
 *
 * The agent's own process is the one writer: its relay counts each call it
 * forwards (`gate.ts`), from what it holds in memory, so a script that edits
 * or deletes the files changes nothing until the agent restarts. A
 * script's process only reads them, to answer early.
 */
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { type Disk, jsonLine, parseLines } from '../../context/disk.ts';
import type { McpCaps } from './config.ts';

/** One call sent, in the ledger: when, and in which wake. Nothing about what it did. */
export const Counted = z.object({ at: z.string(), wake: z.string() });
export type Counted = z.infer<typeof Counted>;

export type Counts = { readonly day: number; readonly wake: number };

export type CallLedger = {
  /** The calls of that day: all of them, and those of `wake` (the day before's too, for a wake across midnight). */
  readonly count: (day: Temporal.PlainDate, wake: string) => Promise<Counts>;
  /**
   * Counts `call` unless `refuse`, given the counts before it, says why
   * not; that reason, or undefined once it is counted. Deciding and
   * counting happen with no wait between, so calls at once can't all take
   * the last place.
   */
  readonly take: (
    day: Temporal.PlainDate,
    call: Counted,
    refuse: (counts: Counts) => string | undefined
  ) => Promise<string | undefined>;
};

const dayFile = (day: Temporal.PlainDate): string => `${day.toString()}.jsonl`;

const counts = (
  today: readonly Counted[],
  yesterday: readonly Counted[],
  wake: string
): Counts => {
  const ofWake = (calls: readonly Counted[]) =>
    calls.filter((call) => call.wake === wake).length;
  return { day: today.length, wake: ofWake(today) + ofWake(yesterday) };
};

type Files = {
  readonly disk: Pick<Disk, 'read' | 'append'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
};

/** The ledger as files in `directory`, read each time: what a script's process answers early from. */
export const fileCallLedger = ({
  disk,
  join,
  directory,
}: Files): CallLedger => {
  const read = async (day: Temporal.PlainDate) =>
    parseLines(Counted, await disk.read(join(directory, dayFile(day))));
  const count = async (day: Temporal.PlainDate, wake: string) =>
    counts(
      ...(await Promise.all([read(day), read(day.subtract({ days: 1 }))])),
      wake
    );
  return {
    count,
    // Only for a single writer: a script's process never takes.
    take: async (day, call, refuse) => {
      const reason = refuse(await count(day, call.wake));
      if (reason !== undefined) return reason;
      await disk.append(join(directory, dayFile(day)), jsonLine(call));
      return undefined;
    },
  };
};

/**
 * The agent's ledger: each day read from disk once, then kept in memory and
 * appended to, so what a script writes to the files doesn't count.
 */
export const heldCallLedger = ({
  disk,
  join,
  directory,
}: Files): CallLedger => {
  const days = new Map<string, Promise<Counted[]>>();
  const held = (day: Temporal.PlainDate): Promise<Counted[]> => {
    const key = day.toString();
    const found = days.get(key);
    if (found !== undefined) return found;
    const loaded = (async () => {
      try {
        return [
          ...parseLines(
            Counted,
            await disk.read(join(directory, dayFile(day)))
          ),
        ];
      } catch (error) {
        // A failed read is tried again next time, not kept; the caller sees it.
        days.delete(key);
        throw error;
      }
    })();
    days.set(key, loaded);
    return loaded;
  };
  const both = async (day: Temporal.PlainDate) => {
    const before = day.subtract({ days: 1 });
    // Only today and yesterday are ever counted again.
    for (const key of days.keys())
      if (key !== day.toString() && key !== before.toString()) days.delete(key);
    return Promise.all([held(day), held(before)]);
  };
  return {
    count: async (day, wake) => counts(...(await both(day)), wake),
    take: async (day, call, refuse) => {
      const [today, yesterday] = await both(day);
      // From here to the push, nothing waits: the place is taken at once.
      const reason = refuse(counts(today, yesterday, call.wake));
      if (reason !== undefined) return reason;
      today.push(call);
      try {
        await disk.append(join(directory, dayFile(day)), jsonLine(call));
      } catch (error) {
        // The call is refused, so it gives its place back.
        today.splice(today.indexOf(call), 1);
        throw error;
      }
      return undefined;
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
