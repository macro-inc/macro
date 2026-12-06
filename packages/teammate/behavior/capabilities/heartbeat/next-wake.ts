/**
 * Telling the control plane when the agent next needs its computer awake,
 * so a hibernated Macro computer is woken for the agent's own schedules.
 */
import type { Log } from '../../context/log.ts';
import { logs } from './config.ts';
import { restartCheck, tick } from './schedules.ts';

/**
 * Reports the next scheduled wake, ISO 8601, or null when nothing is
 * scheduled. False when no Macro computer runs the agent, so there is
 * nothing to keep awake.
 */
export type ReportNextWake = (at: string | null) => Promise<boolean>;

/**
 * The scheduler's `nextWake` hook, by shape: the type is muppet API level 6,
 * and the teammate declares level 5, since the runtime it ships in carries
 * this muppet and a higher `muppetApi` is a contract change for agents.
 */
type NextWake = {
  readonly tell: (at: string | undefined) => void;
  readonly counts: (name: string) => boolean;
};

/** How long a report that failed waits before it is sent again. */
const retryMs = 60_000;

/**
 * Whether a schedule's firing needs the computer awake: anything that acts
 * (a reminder, a wake, a job's resume, a file watch), but not the
 * heartbeat's tick or the restart check, which run whenever the computer is
 * awake anyway, or the computer would never hibernate.
 */
export const wakesComputer = (name: string): boolean =>
  name !== tick && name !== restartCheck;

/**
 * The scheduler's `nextWake`: hands each change to the port without
 * waiting, one report at a time and in order, so an older value never lands
 * after a newer one; a value superseded before its turn isn't sent. A
 * failure is logged and sent again after a minute, as long as it is still
 * the latest. Once the port says no Macro computer runs the agent, nothing
 * more is sent.
 */
export const nextWakeReporter = ({
  reportNextWake,
  log,
  after = (ms, run) => {
    setTimeout(run, ms).unref?.();
  },
}: {
  readonly reportNextWake: ReportNextWake;
  readonly log: Pick<Log, 'event'>;
  /** Runs `run` after `ms`. */
  readonly after?: (ms: number, run: () => void) => void;
}): NextWake => {
  let latest: string | null | undefined;
  let unrecorded = false;
  let sending: Promise<void> = Promise.resolve();
  const note = async (entry: Record<string, unknown>): Promise<void> => {
    try {
      await log.event(logs.schedules, entry);
    } catch (error) {
      console.error(
        `next wake: ${JSON.stringify(entry)}; not logged: ${error}`
      );
    }
  };
  const send = (at: string | null): void => {
    sending = sending.then(async () => {
      if (unrecorded || at !== latest) return;
      try {
        if (await reportNextWake(at)) return;
        unrecorded = true;
        await note({ nextWake: at, unrecorded: 'no Macro computer runs it' });
      } catch (error) {
        await note({ nextWake: at, reportFailed: String(error) });
        after(retryMs, () => send(at));
      }
    });
  };
  return {
    tell: (at) => {
      latest = at ?? null;
      send(latest);
    },
    counts: wakesComputer,
  };
};
