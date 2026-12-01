/**
 * The one committer of the agent's process: what the library writes (job
 * digests, sessions), what a wake changed, and what anyone else changed in
 * the live checkout reach git through it, in batches, so the history reads
 * as a work log and pushes stay well inside agent_git's per-repo budget.
 * Nothing else in the process commits: a wake that ends, and the tick, ask
 * it. The commit itself is the heartbeat's (`commit` in `commit.ts`), under
 * the same git lock as `bin/agent commit` and landing, so there is still one
 * thing at a time touching git.
 *
 * Every `every` it looks (`look`): a changed tree, or commits not pushed,
 * are committed; nothing changed is nothing done, no commit and no push.
 *
 * Pacing: an urgent change (a job created, blocked, reporting or ending)
 * commits within `settle` of the first ask, once at least `gap` has passed
 * since the last commit; anything else waits for the next look.
 * Asks that arrive while one waits or runs join the next batch. A batch
 * that doesn't reach the remote (a refused push, a pull that couldn't run,
 * a busy lock, an error) is tried again, waiting twice as long each time,
 * up to five minutes.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { CommitResult, Pull } from './commit.ts';

/** Why the library wants a commit: what changed, and for which job. */
export type Change = {
  /** What happened, a few words: `created`, `blocked`, `reported`, `done`. */
  readonly what: string;
  /** The job's label, when it is about a job. */
  readonly job?: string;
  /** Commit at the next free slot, not the next beat. */
  readonly urgent: boolean;
  /** Take in the remote's main even with nothing to push (the tick's sync); kept across retries. */
  readonly pull?: Pull;
};

export const pacing = {
  /** How often the committer looks for changes, and how long a change that isn't urgent waits. Nothing changed: nothing happens. */
  every: Temporal.Duration.from({ seconds: 30 }),
  /** How long the first urgent ask waits for others to join it. */
  settle: Temporal.Duration.from({ seconds: 2 }),
  /** The least time between two commits: at most 6 pushes a minute, against agent_git's 30. */
  gap: Temporal.Duration.from({ seconds: 10 }),
} as const;

/** The longest a failing batch waits between tries. */
const longest = Temporal.Duration.from({ minutes: 5 });

export type Pacing = {
  readonly every: Temporal.Duration;
  readonly settle: Temporal.Duration;
  readonly gap: Temporal.Duration;
};

/** What a look finds and asks for: anything that wasn't asked for by name. */
export const saved: Change = { what: 'saved changes', urgent: false };

/** The committer's beat: one event every `every`, for as long as it is read. */
export async function* looks(
  clock: Pick<Clock, 'sleep'>,
  every: Temporal.Duration = pacing.every
): AsyncGenerator<'look'> {
  for (;;) {
    await clock.sleep(every.total('milliseconds'));
    yield 'look';
  }
}

/** How long to wait before committing what is pending, from when it was first asked for and the last commit. */
export const waitFor = (
  {
    firstAsked,
    urgent,
    lastCommit,
    now,
  }: {
    readonly firstAsked: Temporal.Instant;
    readonly urgent: boolean;
    readonly lastCommit: Temporal.Instant | undefined;
    readonly now: Temporal.Instant;
  },
  { every, settle, gap }: Pacing = pacing
): Temporal.Duration => {
  const due = firstAsked.add(urgent ? settle : every);
  const allowed = lastCommit === undefined ? due : lastCommit.add(gap);
  const at = Temporal.Instant.compare(due, allowed) >= 0 ? due : allowed;
  const left = at.since(now);
  return left.sign < 0 ? Temporal.Duration.from({ seconds: 0 }) : left;
};

const quoted = (label: string): string =>
  JSON.stringify(label.length > 60 ? `${label.slice(0, 57)}...` : label);

/** One commit's message for a batch: what happened to which job, in plain words. */
export const batchMessage = (changes: readonly Change[]): string => {
  const [only] = changes;
  if (changes.length === 1 && only !== undefined)
    return only.job === undefined
      ? `teammate: ${only.what}`
      : `teammate: job ${quoted(only.job)} ${only.what}`;
  const jobs = new Set(
    changes.flatMap(({ job }) => (job === undefined ? [] : [job]))
  );
  const [one] = jobs;
  if (
    jobs.size === 1 &&
    one !== undefined &&
    changes.every(({ job }) => job !== undefined)
  ) {
    const whats = [...new Set(changes.map(({ what }) => what))].join(', ');
    return `teammate: job ${quoted(one)} ${whats}`;
  }
  const about =
    jobs.size === 0 ? '' : ` (${jobs.size} job${jobs.size === 1 ? '' : 's'})`;
  return `teammate: ${changes.length} updates${about}`;
};

export type Committer = {
  /** Asks for a commit of what changed. Never throws; the commit happens later. */
  readonly soon: (change: Change) => void;
  /** Commits what is pending now, e.g. before a restart. */
  readonly flush: () => Promise<CommitResult | undefined>;
  /**
   * Commits now, with what is pending, even when nothing is: the tick's
   * sync, which pulls what the owner pushed.
   */
  readonly sync: (what: string) => Promise<CommitResult | undefined>;
  /**
   * One look: when the tree changed or main has commits to push, and
   * nothing is asked for already, asks for a commit. Never throws.
   */
  readonly look: () => Promise<void>;
};

export const committer = ({
  commit,
  unsaved,
  clock,
  log,
  pace = pacing,
}: {
  /** The heartbeat's commit, under the git lock, with this message; `always` takes in the remote's main even with nothing to push. */
  readonly commit: (message: string, pull: Pull) => Promise<CommitResult>;
  /** Whether the tree changed or main has commits to push; read without the lock. */
  readonly unsaved: () => Promise<boolean>;
  readonly clock: Pick<Clock, 'now' | 'sleep'>;
  readonly log: (line: string) => void;
  readonly pace?: Pacing;
}): Committer => {
  let pending: Change[] = [];
  let firstAsked: Temporal.Instant | undefined;
  let lastCommit: Temporal.Instant | undefined;
  /** When the commit now waited for will run; a sooner ask replaces it. */
  let target: Temporal.Instant | undefined;
  let running: Promise<CommitResult | undefined> = Promise.resolve(undefined);
  /** Batches that failed in a row: each doubles the wait, up to `longest`. */
  let failures = 0;
  /** After a failed batch, no commit before this: the backoff, apart from any batching delay. */
  let retryAt: Temporal.Instant | undefined;
  const backoff = (): Temporal.Duration => {
    const seconds = Math.min(
      pace.gap.total('seconds') * 2 ** failures,
      longest.total('seconds')
    );
    return Temporal.Duration.from({ seconds: Math.round(seconds) });
  };

  /**
   * Commits the pending batch after whatever commit is running; with
   * `always`, even an empty one. A `paced` run (a timer's) checks the pacing
   * again once the commit before it has finished, and leaves the batch for
   * a later wait if the gap or a backoff isn't over.
   */
  const run = ({
    always,
    paced,
  }: {
    readonly always?: Change;
    readonly paced?: boolean;
  } = {}): Promise<CommitResult | undefined> => {
    running = running.then(async () => {
      if (paced) {
        const due = dueAt(clock.now());
        if (due !== undefined && Temporal.Instant.compare(due, clock.now()) > 0)
          return undefined;
      }
      const batch = [...pending, ...(always === undefined ? [] : [always])];
      pending = [];
      firstAsked = undefined;
      if (batch.length === 0) return undefined;
      const retry = (why: string): void => {
        // The changes are still in the tree, or committed but not pushed:
        // ask again, backing off, so they aren't stranded.
        pending = [...batch, ...pending];
        firstAsked ??= clock.now();
        failures += 1;
        lastCommit = clock.now();
        const wait = backoff();
        retryAt = clock.now().add(wait);
        log(`committer: ${why}; retrying in ${wait.total('seconds')} s`);
      };
      try {
        const result = await commit(
          batchMessage(batch),
          batch.some(({ pull }) => pull === 'always') ? 'always' : 'when-ahead'
        );
        if (
          result === 'pushed' ||
          result === 'clean' ||
          result === 'committed'
        ) {
          failures = 0;
          retryAt = undefined;
          lastCommit = clock.now();
        } else retry(result);
        return result;
      } catch (error) {
        retry(`failed: ${String(error)}`);
        return undefined;
      }
    });
    return running;
  };

  /**
   * When what is pending may be committed: its batching delay (a short
   * settle if urgent, a beat if not) and the gap since the last commit, or,
   * after a failure, its backoff.
   */
  const dueAt = (now: Temporal.Instant): Temporal.Instant | undefined => {
    if (firstAsked === undefined) return undefined;
    // A failed batch has served its batching delay: it waits out its
    // backoff only (which is never shorter than the gap), and anything new
    // joins it.
    if (retryAt !== undefined) return retryAt;
    return now.add(
      waitFor(
        {
          firstAsked,
          urgent: pending.some(({ urgent }) => urgent),
          lastCommit,
          now,
        },
        pace
      )
    );
  };

  const schedule = (): void => {
    const now = clock.now();
    const at = dueAt(now);
    if (at === undefined) return;
    // One already waits for as soon or sooner: it takes this change too,
    // and checks again when it wakes.
    if (target !== undefined && Temporal.Instant.compare(target, at) <= 0)
      return;
    target = at;
    const mine = at;
    clock
      .sleep(Math.max(0, at.since(now).total('milliseconds')))
      .then(async () => {
        // A sooner ask replaced this wait, and its commit took the batch.
        if (target !== mine) return;
        target = undefined;
        // A commit or a failure since this wait began can make the batch
        // due later (the gap, the backoff): wait again instead.
        const due = dueAt(clock.now());
        if (
          due !== undefined &&
          Temporal.Instant.compare(due, clock.now()) > 0
        ) {
          schedule();
          return;
        }
        await run({ paced: true });
        // What arrived while committing goes in the next batch.
        schedule();
      })
      .catch((error: unknown) => {
        target = undefined;
        log(`committer: scheduling failed: ${String(error)}`);
      });
  };

  const soon = (change: Change): void => {
    pending.push(change);
    firstAsked ??= clock.now();
    schedule();
  };

  return {
    soon,
    flush: () => run(),
    sync: async (what) => {
      const result = await run({
        always: { what, urgent: false, pull: 'always' },
      });
      // A sync that failed left its batch pending, backing off: wait it out.
      schedule();
      return result;
    },
    look: async () => {
      // Something asked for already has its commit coming, or is backing off.
      if (pending.length > 0) return;
      const changed = await unsaved().catch((error: unknown) => {
        log(`committer: looking failed: ${String(error)}`);
        return false;
      });
      if (!changed || pending.length > 0) return;
      // Found by looking, it has waited its beat already.
      pending.push(saved);
      firstAsked = clock.now().subtract(pace.every);
      schedule();
    },
  };
};
