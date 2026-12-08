/**
 * The agent's side of its supervisor: how it asks to be restarted onto code
 * that landed, and how it says a boot was healthy. The supervisor (the image's
 * launcher) restarts it on the marker or the exit, and rolls the repository
 * back to the last good HEAD when boots keep failing.
 */
import { type Clock, isoText } from '@macro-inc/muppet/utilities/time';
import type { Disk } from '../../context/disk.ts';
import type { Git } from './repository.ts';

/** The exit code that means "restart me": not a failure, so the supervisor doesn't count it towards a rollback. */
export const restartExitCode = 75;

/** Asks for a restart: touches the restart marker, then exits with `restartExitCode`. */
export const restarter =
  ({
    disk,
    file,
    clock,
    exit,
  }: {
    readonly disk: Pick<Disk, 'write'>;
    /** The supervisor's restart marker, MUPPET_RESTART_FILE. */
    readonly file: string;
    readonly clock: Pick<Clock, 'now'>;
    readonly exit: (code: number) => void;
  }) =>
  async (): Promise<void> => {
    await disk.write(file, `${isoText(clock.now())}\n`);
    exit(restartExitCode);
  };

/** How long a boot may go unheard while Macro answers before it counts as failed. */
export const listeningDeadlineMs = 3 * 60_000;
/** How often a boot that isn't listening yet asks whether Macro answers. */
export const macroCheckMs = 15_000;

/**
 * Records that this boot was healthy: the HEAD it is running, as one line in
 * `file` (MUPPET_LAST_GOOD_FILE), written atomically. Call it once the
 * behavior is built, its credentials read, presence open and its sources
 * started; it waits until chat is `listening` too (its stream open and a
 * round trip to Macro worked). A boot that can't hear for `deadlineMs` while
 * Macro answers throws, so the launcher counts it as failed. While Macro
 * doesn't answer the boot keeps waiting, and the deadline starts again once
 * it does: an outage of Macro's is not the code's fault, and must not roll
 * the agent's code back. Returns the SHA and how many checks found Macro down.
 */
export const markHealthy = async ({
  git,
  disk,
  file,
  listening,
  macroAnswers,
  sleep,
  now,
  deadlineMs = listeningDeadlineMs,
  checkMs = macroCheckMs,
}: {
  readonly git: (args: readonly string[]) => ReturnType<Git>;
  readonly disk: Pick<Disk, 'write'>;
  readonly file: string;
  readonly listening: () => Promise<void>;
  /** Whether Macro's services answer at all, never throwing. */
  readonly macroAnswers: () => Promise<boolean>;
  readonly sleep: (ms: number) => Promise<void>;
  readonly now: () => number;
  readonly deadlineMs?: number;
  readonly checkMs?: number;
}): Promise<{ readonly sha: string; readonly macroDownChecks: number }> => {
  const heard = listening().then(() => true);
  let macroDownChecks = 0;
  // Since when Macro has answered, as far as the checks know.
  let answeringSince: number | undefined = now();
  while (!(await Promise.race([heard, sleep(checkMs).then(() => false)]))) {
    if (!(await macroAnswers())) {
      macroDownChecks += 1;
      answeringSince = undefined;
      continue;
    }
    answeringSince ??= now();
    if (now() - answeringSince >= deadlineMs)
      throw new Error(
        "not listening: Macro answers, but chat's event stream didn't open, or its round trip failed, in time"
      );
  }
  const head = await git(['rev-parse', '--verify', 'HEAD']);
  const sha = head.stdout.trim();
  if (head.code !== 0 || sha === '')
    throw new Error(
      `can't read HEAD to mark this boot healthy: ${head.stderr.trim().slice(0, 300)}`
    );
  await disk.write(file, `${sha}\n`);
  return { sha, macroDownChecks };
};

/** How long one check of a service's health may take. */
const healthTimeoutMs = 10_000;

/**
 * Whether Macro answers: every one of `hosts` answers `GET /health` with
 * less than a 500 in time. A refused connection, a timeout or a gateway's
 * 502–504 is Macro down; anything else is an answer.
 */
export const answersHealth =
  (
    hosts: readonly string[],
    fetchHealth: (url: string, signal: AbortSignal) => Promise<Response> = (
      url,
      signal
    ) => fetch(url, { signal })
  ) =>
  async (): Promise<boolean> => {
    const answers = await Promise.all(
      hosts.map((host) =>
        fetchHealth(`${host}/health`, AbortSignal.timeout(healthTimeoutMs))
          .then(({ status }) => status < 500)
          .catch(() => false)
      )
    );
    return answers.every(Boolean);
  };
