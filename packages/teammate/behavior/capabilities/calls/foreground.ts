/**
 * Work asked for on a call is done while the call goes on: `hand_off`
 * starts the job at once, and the call watches it. Its updates and its
 * result are said on the call, the people there can steer it through the
 * brain (`steer_job`) or stop it (`stop_job`), and it outlives the call if
 * the call ends first. Background stays the default off a call.
 */
import type { Digest } from '../jobs/digest.ts';

/** How often a call reads its jobs. */
export const foregroundPollMs = 5_000;
/** The most of one update said aloud. */
export const updateMostChars = 240;
/** The most of a result said aloud; the rest is where the job reports. */
export const resultMostChars = 400;

/** A job the call is watching: how many of its reports were said. */
export type Watched = {
  readonly id: string;
  readonly label: string;
  readonly said: number;
  readonly over: boolean;
};

const clip = (text: string, most: number): string => {
  const clean = text.trim().replace(/\s+/g, ' ');
  return clean.length <= most ? clean : `${clean.slice(0, most - 1)}…`;
};

/**
 * What to say about a watched job now, from its digest, and what the call
 * then knows of it. Each report is said once; the job's end once.
 */
export const progress = (
  watched: Watched,
  digest: Digest | undefined
): { readonly say: readonly string[]; readonly next: Watched } => {
  if (watched.over || digest === undefined) return { say: [], next: watched };
  const fresh = digest.reports.slice(watched.said);
  const say = fresh.map((report) => {
    if (report.kind === 'milestone')
      return `On ${watched.label}: ${clip(report.text, updateMostChars)}`;
    if (report.kind === 'blocker')
      return `${watched.label} needs something: ${clip(report.text, updateMostChars)}`;
    return report.outcome === 'failed'
      ? `${watched.label} didn't work out. ${clip(report.text, resultMostChars)}`
      : `${watched.label} is done. ${clip(report.text, resultMostChars)}`;
  });
  const cancelled = digest.status === 'cancelled';
  const over =
    cancelled || digest.status === 'done' || digest.status === 'failed';
  return {
    say: cancelled ? [...say, `Stopped ${watched.label}.`] : say,
    next: { ...watched, said: digest.reports.length, over },
  };
};
