/**
 * The owner's time zone, which Macro answers (`macro.me.ownerTimeZone()`:
 * the default they set in Macro's calendar settings, else their primary
 * calendar's, else none). The agent never records or sets it: only its
 * owner can, in Macro.
 *
 * The owner's day (`Config.timeZone`: budgets, caps, schedules' default
 * zone) is Macro's answer as the agent's process starts (`learn`), kept in
 * the agent's state so the scripts it starts read the same day. Each
 * prompt's `<current_time>` reads Macro's answer again (`current`).
 */
import type { Trace } from '../agent/trace.ts';
import type { Disk } from './disk.ts';

const stateOwner = 'owner-time-zone';

/** Where the agent's process keeps Macro's last answer, for scripts' processes to read; volatile. */
export const ownerTimeZoneFile = (
  state: { readonly run: (owner: string) => string },
  join: (...parts: readonly string[]) => string
): string => join(state.run(stateOwner), 'zone');

/** How long Macro's answer serves `<current_time>` before it is read again. */
export const ownerTimeZoneFreshMs = 5 * 60_000;

/**
 * The span of each read of Macro's answer for a prompt, and its outcome:
 * `known`, `none`, `unknown` (a zone this runtime can't keep time in, used as
 * none) or `unavailable`.
 */
export const ownerTimeZoneReadSpan = 'agent.owner_time_zone.read';
export const ownerTimeZoneOutcome = 'agent.owner_time_zone.outcome';

/**
 * Thrown by `current` when Macro can't be read (unreachable, a missing route,
 * an error) and no earlier answer is known: the zone is unavailable, which is
 * not Macro saying the owner has none, so nobody is asked for it.
 */
export class OwnerTimeZoneUnavailable extends Error {
  constructor() {
    super("Macro couldn't be read for the owner's time zone");
    this.name = 'OwnerTimeZoneUnavailable';
  }
}

/** How long the agent's start waits on Macro before it keeps the last answer. */
const learnTimeoutMs = 10_000;

/** Whether `zone` is an IANA zone this runtime can keep time in. */
const known = (zone: string): boolean => {
  try {
    new Intl.DateTimeFormat('en-US', { timeZone: zone });
    return true;
  } catch {
    return false;
  }
};

/** The zone a file's text names, or undefined for none, or one this runtime can't use. */
const zoneIn = (text: string | undefined): string | undefined => {
  const zone = text?.trim();
  return zone === undefined || zone === '' || !known(zone) ? undefined : zone;
};

export type OwnerTimeZone = {
  /** The zone of the owner's day: Macro's answer as the agent's process started, UTC while Macro knows none. */
  readonly day: () => string;
  /**
   * Reads Macro's answer as the agent's process starts and keeps it as the
   * owner's day, for this process and the scripts it starts. When Macro
   * can't be read in time, the last answer stays.
   */
  readonly learn: () => Promise<void>;
  /**
   * The owner's zone for a prompt's `<current_time>`: Macro's answer, read
   * again once it is `ownerTimeZoneFreshMs` old, so a wake's prompts and a
   * call's lines don't each wait on it; undefined only when Macro answered
   * that it knows none. When Macro can't be read, the last answer; with none,
   * it throws `OwnerTimeZoneUnavailable`.
   */
  readonly current: () => Promise<string | undefined>;
};

export const ownerTimeZone = ({
  read,
  initial,
  file,
  disk,
  now,
  trace,
}: {
  /** Macro's answer: the owner's IANA zone, or undefined when Macro knows none. Throws when Macro can't be read. */
  readonly read: () => Promise<string | undefined>;
  /** The file's text as the process started: the agent's process's last answer. */
  readonly initial: string | undefined;
  readonly file: string;
  readonly disk: Pick<Disk, 'write'>;
  /** Milliseconds on a clock that only moves forward. */
  readonly now: () => number;
  readonly trace: Trace;
}): OwnerTimeZone => {
  let day = zoneIn(initial);
  let last:
    | { readonly zone: string | undefined; readonly at: number }
    | undefined;

  // A zone this runtime can't keep time in counts as none: kept as the
  // owner's day, it would make every date in it throw.
  const answer = async (): Promise<{
    readonly zone: string | undefined;
    readonly unknown: boolean;
  }> => {
    const given = await read();
    const zone = zoneIn(given);
    const unknown = given !== undefined && zone === undefined;
    if (unknown)
      console.warn(
        "Macro named an owner's time zone this runtime doesn't know; using UTC"
      );
    last = { zone, at: now() };
    return { zone, unknown };
  };

  return {
    day: () => day ?? 'UTC',
    learn: async () => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      const late = new Promise<never>((_, reject) => {
        timer = setTimeout(
          () => reject(new Error('Macro did not answer in time')),
          learnTimeoutMs
        );
      });
      try {
        const { zone } = await Promise.race([answer(), late]);
        day = zone;
        await disk.write(file, `${zone ?? ''}\n`);
      } catch (error) {
        console.warn(
          "could not read the owner's time zone; the owner's day stays as it was",
          error
        );
      } finally {
        clearTimeout(timer);
      }
    },
    current: async () => {
      if (last !== undefined && now() - last.at < ownerTimeZoneFreshMs)
        return last.zone;
      return trace(ownerTimeZoneReadSpan, async (span) => {
        try {
          const { zone, unknown } = await answer();
          span.set(
            ownerTimeZoneOutcome,
            unknown ? 'unknown' : zone === undefined ? 'none' : 'known'
          );
          return zone;
        } catch (error) {
          span.set(ownerTimeZoneOutcome, 'unavailable');
          console.warn(
            "could not read the owner's time zone; using the last answer",
            error
          );
          // Only an answer Macro gave counts: this process's last, else the
          // zone its start was given. Without one the zone is unavailable.
          if (last !== undefined) return last.zone;
          if (day !== undefined) return day;
          throw new OwnerTimeZoneUnavailable();
        }
      });
    },
  };
};
