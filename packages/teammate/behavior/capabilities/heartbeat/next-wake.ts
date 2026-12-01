/**
 * The port that tells the control plane when the agent next needs its
 * computer awake, so a hibernated computer is woken for its own schedules.
 */
import type { Log } from '../../context/log.ts';
import { logs } from './config.ts';
import { tick } from './schedules.ts';

/** Reports the next scheduled wake, ISO 8601, or null when nothing is scheduled. */
export type ReportNextWake = (at: string | null) => Promise<void>;

/** Where nothing can be told: reports nothing. */
export const unreported: ReportNextWake = async () => undefined;

/** How long a report that failed waits before it is sent again. */
const retryMs = 60_000;

/**
 * The scheduler's `onNextWake`: hands each change to the port without
 * waiting, one report at a time and in order, so an older value never lands
 * after a newer one; a value superseded before its turn isn't sent. A
 * failure is logged and sent again after a minute, as long as it is still
 * the latest.
 */
export const nextWakeListener = ({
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
}) => {
  let latest: string | null | undefined;
  let sending: Promise<void> = Promise.resolve();
  const send = (at: string | null): void => {
    sending = sending.then(async () => {
      if (at !== latest) return;
      try {
        await reportNextWake(at);
      } catch (error) {
        await log
          .event(logs.schedules, { nextWake: at, reportFailed: String(error) })
          .catch(() => undefined);
        after(retryMs, () => send(at));
      }
    });
  };
  return (at: string | undefined): void => {
    latest = at ?? null;
    send(latest);
  };
};

/**
 * Whether a schedule's firing needs the computer awake: anything that acts
 * (a reminder, a wake, a job's resume, a file watch), but not the
 * heartbeat's tick, which runs whenever the computer is awake anyway.
 */
export const wakesComputer = (name: string): boolean => name !== tick;
