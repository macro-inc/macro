/**
 * Restarting onto code that landed, once nothing is running. A landing only
 * records that a restart is pending (`restartPending`), in the heartbeat's
 * run state, so a crash or a stop doesn't forget it, and sets the
 * one-minute check (`restart-check`). The check is there only while a
 * restart is pending: the pass removes it once none is, and a boot sets it
 * again when one still is (`armIfPending`). The agent's process checks
 * (`restartPass`): it restarts when no wake (a job's
 * run is one) and no call is running, at most once in `guard`, and after
 * `maxWait` restarts anyway, saying what it cut off, so a wake that never
 * ends can't hold the old code forever. A process that started after the
 * landing already runs its code, so the pending restart is done.
 *
 * `decideRestart` is the decision, pure; the pass gathers the facts through
 * its ports and acts. The restart itself is still the supervisor's marker
 * (`restarter`), so a new boot that keeps failing is rolled back as before.
 */
import { errorMessage } from '@macro-inc/muppet/core/error';
import { instant, isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';

/** A landing the agent hasn't restarted onto yet. */
export const Pending = z.object({
  /** The newest landed SHA, and its branch. */
  sha: z.string(),
  branch: z.string(),
  /** When the first landing since the last restart landed: the wait counts from here. */
  since: z.string(),
  /** When the newest landed: a process started after it runs its code. */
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
  /** After waiting this long since the landing, restart even if something runs. */
  readonly maxWait: Temporal.Duration;
};

export type RestartDecision =
  /** Nothing landed since the last restart. */
  | { readonly action: 'none' }
  /** This process started after the landing, so it runs that code already. */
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

/** What a landing does instead of restarting: records the restart as pending. */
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
