/**
 * Restarting onto a new HEAD, once nothing is running. Whatever moves HEAD
 * off the behavior this process booted on records that a restart is
 * pending (`restartPending`), in the heartbeat's run state, so a crash or a
 * stop doesn't forget it: a landing, an answer to a brain migration, and
 * any other move outside `state/` that a heartbeat commit finds
 * (`restartOnHeadMove`), such as the agent's own commit of its code or the
 * owner's commits a pull brought in. Until the agent runs HEAD, the guest's
 * runtime updater refuses (`liveBehaviorDiffersFromHead`). Recording also
 * sets the one-minute check (`restart-check`). The check is there only
 * while a restart is pending: the pass removes it once none is, and a boot
 * sets it again when one still is (`armIfPending`). The agent's process
 * checks (`restartPass`): it restarts when no wake (a job's run is one) and
 * no call is running, at most once in `guard`, and after `maxWait` restarts
 * anyway, saying what it cut off, so a wake that never ends can't hold the
 * old code forever. A process that started after the move already runs its
 * code, so the pending restart is done.
 *
 * `decideRestart` is the decision, pure; the pass gathers the facts through
 * its ports and acts. The restart itself is still the supervisor's marker
 * (`restarter`), so a new boot that keeps failing is rolled back as before.
 */
import { errorMessage } from '@macro-inc/muppet/core/error';
import { instant, isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import type { Repository } from './repository.ts';

/** A HEAD the agent hasn't restarted onto yet: a landing's, or any other move. */
export const Pending = z.object({
  /** The newest SHA to restart onto, and its branch. */
  sha: z.string(),
  branch: z.string(),
  /** When the first move since the last restart was recorded: the wait counts from here. */
  since: z.string(),
  /** When the newest was recorded: a process started after it runs its code. */
  at: z.string(),
});
export type Pending = z.infer<typeof Pending>;

/** The heartbeat's restart file. */
export const RestartRecord = z.object({
  pending: Pending.optional(),
  /** When the agent last asked its supervisor for a restart. */
  asked: z.string().optional(),
});
export type RestartRecord = z.infer<typeof RestartRecord>;

export type RestartFacts = {
  readonly pending: Pending | undefined;
  /** When this process started. */
  readonly startedAt: Temporal.Instant;
  /** When a restart was last asked for, if one was. */
  readonly asked: Temporal.Instant | undefined;
  /** What a restart now would cut off, in words; empty when nothing. */
  readonly busy: readonly string[];
  readonly now: Temporal.Instant;
};

export type RestartLimits = {
  /** No restart within this long of the last one (or of this process's start). */
  readonly guard: Temporal.Duration;
  /** After waiting this long since the first move, restart even if something runs. */
  readonly maxWait: Temporal.Duration;
};

export type RestartDecision =
  /** Nothing to restart onto since the last restart. */
  | { readonly action: 'none' }
  /** This process started after the move, so it runs that code already. */
  | { readonly action: 'done' }
  | { readonly action: 'wait'; readonly why: string }
  /** `cutOff`: what is still running, when the wait ran out. */
  | { readonly action: 'restart'; readonly cutOff?: string };

const after = (
  a: Temporal.Instant,
  b: Temporal.Instant | undefined
): Temporal.Instant =>
  b === undefined || Temporal.Instant.compare(a, b) >= 0 ? a : b;

const minutes = (duration: Temporal.Duration): number =>
  duration.total('minutes');

/** Whether to restart now, from the facts. Pure. */
export const decideRestart = (
  { pending, startedAt, asked, busy, now }: RestartFacts,
  { guard, maxWait }: RestartLimits
): RestartDecision => {
  if (pending === undefined) return { action: 'none' };
  if (Temporal.Instant.compare(instant(pending.at), startedAt) < 0)
    return { action: 'done' };
  const last = after(startedAt, asked);
  if (Temporal.Instant.compare(last.add(guard), now) > 0)
    return {
      action: 'wait',
      why: `the last restart was under ${minutes(guard)}m ago`,
    };
  if (busy.length === 0) return { action: 'restart' };
  // A pending this process hadn't cleared yet can't make the wait start before it did.
  const waited = now.since(after(instant(pending.since), startedAt));
  if (Temporal.Duration.compare(waited, maxWait) >= 0)
    return { action: 'restart', cutOff: busy.join('; ') };
  return { action: 'wait', why: busy.join('; ') };
};

/** `count` of `word`, pluralised. */
export const counted = (count: number, word: string): string =>
  `${count} ${word}${count === 1 ? '' : 's'}`;

/**
 * What the running wakes would lose to a restart, or undefined when none
 * runs. A job's run is a wake: it is counted, and named as a job.
 */
export const wakesBusy = (
  running: readonly { readonly job?: unknown }[]
): string | undefined => {
  if (running.length === 0) return undefined;
  const jobs = running.filter((wake) => wake.job !== undefined).length;
  return `${counted(running.length, 'wake')} running${jobs === 0 ? '' : ` (${counted(jobs, 'job')})`}`;
};

export type RestartPorts = {
  /** Runs `act` holding the restart file's lock, so a landing in a script and the pass never overwrite each other. */
  readonly locked: <Value>(act: () => Promise<Value>) => Promise<Value>;
  readonly read: () => Promise<RestartRecord | undefined>;
  readonly write: (record: RestartRecord) => Promise<void>;
  readonly now: () => Temporal.Instant;
  /** Sets the one-minute check (resumed, if it was paused). */
  readonly arm: () => Promise<void>;
};

/** What a move of HEAD (a landing, say) does instead of restarting: records the restart as pending. */
export const restartPending =
  (ports: RestartPorts) =>
  (landed: { readonly sha: string; readonly branch: string }): Promise<void> =>
    ports.locked(async () => {
      const record = (await ports.read()) ?? {};
      const at = isoText(ports.now());
      await ports.write({
        ...record,
        pending: {
          sha: landed.sha,
          branch: landed.branch,
          since: record.pending?.since ?? at,
          at,
        },
      });
      await ports.arm();
    });

/** One heartbeat commit's check of HEAD against the boot: a span, with its outcome as a class. */
const headMoveSpan = 'agent.restart.head_move';

/**
 * What the guest's runtime updater compares between the boot and HEAD:
 * behavior apart from persisted state (`diff_quiet` in
 * `tooling/teammates_admin/src/guest/transaction/system.rs`), from the
 * repository's top, where the agent's git runs.
 */
const behaviorPathspecs = ['.', ':(exclude)state'] as const;

/**
 * How HEAD stands against the boot: where it booted, the move only under
 * `state/` (nothing a restart changes), already pending, recorded now, or
 * unreadable (git failed, e.g. the boot's commit is gone).
 */
export type HeadMove =
  | 'unmoved'
  | 'state-only'
  | 'pending'
  | 'recorded'
  | 'unreadable';

export type HeadMovePorts = {
  /** The HEAD this process booted on. */
  readonly booted: string;
  readonly read: RestartPorts['read'];
  /** `restartPending`, with the restart file's ports. */
  readonly record: (moved: {
    readonly sha: string;
    readonly branch: string;
  }) => Promise<void>;
};

const headMoveOf = async (
  { git }: Pick<Repository, 'git'>,
  { booted, read, record }: HeadMovePorts
): Promise<HeadMove> => {
  const parsed = await git(['rev-parse', '--verify', '-q', 'HEAD']);
  if (parsed.code !== 0) return 'unreadable';
  const head = parsed.stdout.trim();
  if (head === booted) return 'unmoved';
  if ((await read())?.pending?.sha === head) return 'pending';
  const diff = await git([
    'diff',
    '--quiet',
    '--no-ext-diff',
    '--no-textconv',
    '--ignore-submodules=all',
    booted,
    head,
    '--',
    ...behaviorPathspecs,
  ]);
  if (diff.code === 0) return 'state-only';
  if (diff.code !== 1) return 'unreadable';
  // Detached, HEAD is the only name it has.
  const branch =
    (await git(['symbolic-ref', '--short', '-q', 'HEAD'])).stdout.trim() ||
    'HEAD';
  await record({ sha: head, branch });
  return 'recorded';
};

/**
 * After a heartbeat commit, with the git lock still held: when HEAD's
 * behavior differs from what this process booted on, outside `state/`,
 * records the restart onto HEAD as pending, as a landing does. That covers
 * every other move: the agent's own commit of its code, and the owner's
 * commits the commit's pull fast-forwarded or replayed into the live
 * checkout. Uncommitted changes are left alone: a restart runs HEAD, so it
 * can't take them in. A HEAD already pending is not written again.
 */
export const restartOnHeadMove = (
  repository: Pick<Repository, 'git' | 'trace'>,
  ports: HeadMovePorts
): Promise<HeadMove> =>
  repository.trace(headMoveSpan, async (span) => {
    const move = await headMoveOf(repository, ports);
    span.set('agent.restart.head_move', move);
    if (move === 'unreadable') span.fail?.('unreadable');
    return move;
  });

/** At a boot: sets the check again when a restart is still pending, in case it was removed or paused. */
export const armIfPending = async (ports: RestartPorts): Promise<boolean> => {
  const pending = (await ports.read())?.pending;
  if (pending === undefined) return false;
  await ports.arm();
  return true;
};

export type PassPorts = RestartPorts & {
  /** This process's start. */
  readonly startedAt: Temporal.Instant;
  /** What is running, each in a few words; a reporter that fails reads as busy. */
  readonly busy: readonly (() => Promise<string | undefined>)[];
  /** Asks the supervisor for the restart (`restarter`). */
  readonly restart: () => Promise<void>;
  /** Removes the one-minute check: nothing is pending. */
  readonly disarm: () => Promise<void>;
  /** Whether HEAD holds this commit: false when a boot rolled the landing back. */
  readonly onHead: (sha: string) => Promise<boolean>;
  readonly limits: RestartLimits;
  /** Adds a line to the heartbeat log. */
  readonly log: (entry: object) => Promise<void>;
};

const busyNow = async (
  reporters: PassPorts['busy']
): Promise<readonly string[]> =>
  (
    await Promise.all(
      reporters.map((report) =>
        report().catch(
          (error: unknown) => `couldn't tell what runs: ${errorMessage(error)}`
        )
      )
    )
  ).flatMap((line) => (line === undefined ? [] : [line]));

/**
 * One pass, every minute in the agent's process: decide, and act on it. A
 * wait is logged when its reason changes (`said` holds the last one), not
 * every minute. Returns the decision.
 */
export const restartPass = async (
  ports: PassPorts,
  said: Map<'wait', string>
): Promise<RestartDecision> =>
  ports.locked(async () => {
    const record = (await ports.read()) ?? {};
    const { pending } = record;
    const decision = decideRestart(
      {
        pending,
        startedAt: ports.startedAt,
        asked: record.asked === undefined ? undefined : instant(record.asked),
        // Nothing pending reads nothing else.
        busy: pending === undefined ? [] : await busyNow(ports.busy),
        now: ports.now(),
      },
      ports.limits
    );
    if (decision.action !== 'wait') said.delete('wait');
    if (decision.action === 'none') {
      await ports.disarm();
      return decision;
    }
    const sha = pending?.sha.slice(0, 12);
    if (decision.action === 'done') {
      const { pending: _, ...rest } = record;
      await ports.write(rest);
      const kept = pending !== undefined && (await ports.onHead(pending.sha));
      await ports.log({
        line: kept
          ? `restart: running ${sha}, which landed`
          : `restart: ${sha} landed, but this boot doesn't hold it: rolled back after failed boots`,
      });
      await ports.disarm();
      return decision;
    }
    if (decision.action === 'wait') {
      if (said.get('wait') !== decision.why) {
        said.set('wait', decision.why);
        await ports.log({
          line: `restart: onto ${sha} waits: ${decision.why}`,
        });
      }
      return decision;
    }
    // The pending landing stays until a process started after it says it
    // is done: a restart that never comes is asked for again after the guard.
    await ports.write({ ...record, asked: isoText(ports.now()) });
    await ports.log({
      line:
        decision.cutOff === undefined
          ? `restart: onto ${sha}, nothing running`
          : `restart: onto ${sha} after waiting ${minutes(ports.limits.maxWait)}m, cutting off ${decision.cutOff}`,
    });
    await ports.restart();
    return decision;
  });
