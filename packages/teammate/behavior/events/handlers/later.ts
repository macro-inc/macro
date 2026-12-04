/**
 * The job runner, in the agent's own process: a pool of jobs at once (the
 * most urgent first, one on the computer), picked from the digests the moment one is handed over (the digests' directory is
 * watched, so a script's `doLater` starts a job without waiting on a poll),
 * when a run ends, when a blocked job is answered, at boot, and on a
 * one-minute scan in case a change went unseen. Every change to a digest
 * asks the committer for a commit, so the job's state reaches the
 * repository's remote within seconds.
 */
import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import type { Fired, Schedules } from '@macro-inc/muppet/utilities/schedules';
import { isoText } from '@macro-inc/muppet/utilities/time';
import type { Trace, TraceSpan } from '../../agent/trace.ts';
import type { Conversation, Incoming } from '../../capabilities/chat/entry.ts';
import type { History } from '../../capabilities/chat/history.ts';
import { rescueTask, threadOf } from '../../capabilities/chat/prompt.ts';
import type {
  Change,
  Committer,
} from '../../capabilities/heartbeat/committer.ts';
import { ensureInternal } from '../../capabilities/heartbeat/schedules.ts';
import {
  answeredWhileRunning,
  claim,
  type Digest,
  ended,
  endingOf,
  finalOf,
  finished,
  interrupted,
  lost,
  matchAnswer,
  needsFallback,
  paused,
  picks,
  resumed,
  unpaused,
  waited,
} from '../../capabilities/jobs/digest.ts';
import { quietPrefix, scanSchedule } from '../../capabilities/jobs/names.ts';
import {
  fallbackText,
  lastActivity,
  quietText,
  runRequest,
} from '../../capabilities/jobs/reports.ts';
import {
  type JobTasks,
  jobPriorityOf,
  type Synced,
  taskPriorityOf,
  taskStatusOf,
  taskWork,
} from '../../capabilities/jobs/tasks.ts';
import tasksText from '../../capabilities/later/handed.md' with {
  type: 'text',
};
import { deliver, type LaterContext } from '../../capabilities/later/index.ts';
import type { StatusPorts } from '../../capabilities/status/context.ts';
import type { Job, RunningWakes } from '../../capabilities/steer/running.ts';
import type { Log } from '../../context/log.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import { fill } from '../../prompt/fill.ts';
import type { chatSources } from '../sources/chat.ts';
import { recordOutcome, wakeOutcome } from './outcome.ts';
import type { Section } from './prompt.ts';
import { answerOrphans, type Orphans } from './steer.ts';

/** What a rescue of an unanswered conversation is named. */
const rescueLabel = 'answer a conversation a reply run left unanswered';
/** A job's run, from its start to its end, in the trace of the hand-over that set it. */
const taskSpan = 'agent.task';
const quietSpan = 'agent.task.quiet_check';
const resumeSpan = 'agent.job.resume';
const recoverSpan = 'agent.job.recover';
const laterLog = 'later';
const scanEvery = '1m';

/** How long a running job may go without a sign of life before whoever waits is told. */
export const quietAfter = Temporal.Duration.from({ minutes: 10 });
/** How often a job that stays quiet is mentioned again. */
export const quietAgain = Temporal.Duration.from({ minutes: 30 });

/** What the runner uses of the context. */
export type Runner = Pick<LaterContext, 'jobs' | 'post' | 'clock'> & {
  readonly schedules: Pick<Schedules, 'set' | 'remove' | 'list' | 'pause'>;
  readonly trace: Trace;
  readonly log: Pick<Log, 'event'>;
  readonly commits: Pick<Committer, 'soon'>;
  readonly boot: { readonly bootId: string };
  /**
   * The pool: the jobs this process is running (at most `size`), and
   * whether it is choosing what to start now (`again` if asked meanwhile).
   */
  readonly pool: Pool;
  /**
   * Why no new job may start now, or undefined: a spending limit reached.
   * Today the teammate's daily budget; the team's monthly limit joins it
   * with #12866.
   */
  readonly holds: () => Promise<string | undefined>;
  /** Each digest's last change as the runner saw it, to tell what changed. */
  readonly seen: Map<string, string>;
  readonly tasks: JobTasks;
  /** What was done to each job's Macro task. */
  readonly synced: Map<string, Synced>;
  /** The running jobs whose Macro task is timed, oldest start first: job id to task id. */
  readonly timing: Map<string, string>;
  /** Where the wake running a job is found, so a message for the job reaches that wake; and the messages a finished job left unread (`steer`). */
  readonly steer: Orphans['steer'] & {
    readonly running: Pick<RunningWakes, 'expect' | 'unexpect'>;
  };
  readonly work: Orphans['work'];
  /** The status line, told which job runs. */
  readonly status: Pick<StatusPorts, 'signal' | 'jobEnded'>;
  /** Writes the work log's line for a job that ended cancelled (who stopped it). Never throws. */
  readonly logCancelled: (job: Digest) => Promise<void>;
};

/**
 * A job's run in this process, from just before its claim: `over` once it
 * is settled and its place freed, which a cancel waits on (`cancelJob`).
 */
export type JobRun = {
  readonly over: Promise<void>;
  readonly end: () => void;
};

/** A run not started yet. */
export const jobRun = (): JobRun => {
  const { promise, resolve } = Promise.withResolvers<void>();
  return { over: promise, end: resolve };
};

/** The jobs one process runs at once. */
export type Pool = {
  readonly size: number;
  /** Each job running here, by id. */
  readonly running: Map<string, JobRun>;
  picking: boolean;
  again: boolean;
};

/** An empty pool of `size`. */
export const pool = (size: number): Pool => ({
  size,
  running: new Map(),
  picking: false,
  again: false,
});

/** A job as the steer area knows it: its id, label, and where it reports back. */
const steerJobOf = (job: Digest): Job => ({
  taskId: job.id,
  label: job.label,
  ...(job.asker === undefined
    ? {}
    : {
        channelId: job.asker.channelId,
        ...(job.asker.root === undefined ? {} : { root: job.asker.root }),
      }),
});

/**
 * How many times credits came back in this process (`usage.restored`): a
 * run refused for credits before the latest one isn't paused, since nothing
 * would wake it again.
 */
export type Restores = { count: number };

/** The runner with what it runs a job's wake through, and the restores it checks a pause against. */
export type Running = Runner & {
  readonly wake: (request: string) => Promise<Woke>;
  readonly restores: Restores;
};

/**
 * How a run's wake ended, for the job. `credits`: its payer ran out of AI
 * credits, which the owner is told of (`budget.ts`), so the job pauses
 * (`hold`) with no line of its own. A wake called off is `failed` here: the
 * cancel on the job's digest decides how it ends (`endingOf`).
 */
export type RunWoke = 'done' | 'failed' | 'timed_out' | 'credits';

export const wokeAs = (woke: Woke): RunWoke => {
  const { outcome, category } = wakeOutcome(woke);
  if (outcome === 'done') return 'done';
  if (category === 'credits') return 'credits';
  return category === 'timed_out' ? 'timed_out' : 'failed';
};

const quietName = (jobId: string): string => `${quietPrefix}${jobId}`;

const scheduleQuietCheck = async (
  { schedules, clock }: Pick<Runner, 'schedules' | 'clock'>,
  jobId: string,
  after: Temporal.Duration
): Promise<void> => {
  const set = await schedules.set(quietName(jobId), {
    at: isoText(clock.now().add(after)),
    internal: true,
    why: `whether job ${jobId} has gone quiet`,
  });
  if (set.kind === 'invalid') throw new Error(set.error);
};

const ask = (
  { commits }: Pick<Runner, 'commits'>,
  digest: Pick<Digest, 'label'>,
  what: string,
  urgent: boolean
): void => {
  const change: Change = { what, job: digest.label, urgent };
  commits.soon(change);
};

/** How a run is closed: the job's next digest, and a line to say for it, if any. */
type Closing = { readonly next: Digest; readonly say?: string };

/**
 * Closes a run under the job's lock: `decide` sees the digest as it is now
 * and says how it ends. A line said for the run is on record as pending
 * before it is posted, so a restart in between never says it twice, then
 * recorded with Macro's answer.
 */
const close = async (
  context: Runner,
  jobId: string,
  decide: (digest: Digest) => Closing | undefined
): Promise<Digest | undefined> => {
  const { jobs, post } = context;
  const decided: { closing?: Closing } = {};
  const after = await jobs.change(jobId, (now) => {
    if (now === undefined) return undefined;
    const closing = decide(now);
    if (closing === undefined) return undefined;
    decided.closing = closing;
    const { next, say } = closing;
    return say === undefined || next.run === undefined
      ? next
      : { ...next, run: { ...next.run, fallback: { status: 'pending' } } };
  });
  const closing = decided.closing;
  if (closing === undefined) return after;
  ask(context, closing.next, closing.next.status, true);
  if (closing.say === undefined) return after;
  const delivery = await deliver(post, closing.next, closing.say);
  return jobs.change(jobId, (now) =>
    now?.run?.fallback?.status === 'pending'
      ? { ...now, run: { ...now.run, fallback: delivery } }
      : undefined
  );
};

/** The line a run's end says for it, if it must say one: a final word that didn't get through, tried again, or the fallback. */
const lineFor = (
  digest: Digest,
  outcome: ReturnType<typeof endingOf>,
  woke: Exclude<RunWoke, 'credits'>
): string | undefined => {
  const final = finalOf(digest);
  if (final?.delivery.status === 'failed') return final.text;
  return needsFallback(digest, outcome)
    ? fallbackText(digest.label, woke)
    : undefined;
};

/**
 * Ends a job's run of this boot: its final word is the run's own if it gave
 * one that got through; a final word that didn't is tried once more; a run
 * called off (`cancelJob`) without one ends cancelled, with nothing said; a
 * run that gave none and isn't waiting on a person has one said for it
 * ("stopped before finishing" for a run that ended in order). Then the slot
 * is free.
 */
export const settle = async (
  context: Runner,
  jobId: string,
  woke: Exclude<RunWoke, 'credits'>
): Promise<Digest | undefined> => {
  const { clock, schedules, boot } = context;
  await schedules.remove(quietName(jobId));
  return close(context, jobId, (digest) => {
    if (digest.status !== 'running' || digest.run?.bootId !== boot.bootId)
      return undefined;
    const outcome = endingOf(digest, woke);
    const say = lineFor(digest, outcome, woke);
    return {
      next: ended(digest, outcome, clock.now()),
      ...(say === undefined ? {} : { say }),
    };
  });
};

/**
 * Pauses a job of this boot whose run was refused for credits: nothing is
 * said for it, and the slot is free. If credits came back while the run was
 * being refused (`restores` moved since `before`), it goes straight back in
 * line instead: no later `usage.restored` would wake it.
 */
export const hold = async (
  context: Running,
  jobId: string,
  before: number
): Promise<Digest | undefined> => {
  const { clock, schedules, boot, restores } = context;
  await schedules.remove(quietName(jobId));
  return close(context, jobId, (digest) => {
    if (digest.status !== 'running' || digest.run?.bootId !== boot.bootId)
      return undefined;
    // Called off while it was being refused: it is over, not paused.
    if (digest.cancel !== undefined)
      return { next: ended(digest, 'cancelled', clock.now()) };
    const held = paused(digest, clock.now());
    if (restores.count === before) return { next: held };
    return { next: unpaused(held, clock.now()) ?? held };
  });
};

/**
 * Times a run on its job's Macro task, as a person's timer: started as the
 * run starts. The teammate has one timer, so of runs at once the newest is
 * timed. Failures are on the span and the log; the run goes on.
 */
const startTiming = async (
  context: Pick<Runner, 'tasks' | 'timing' | 'log'>,
  span: TraceSpan,
  job: Digest
): Promise<void> => {
  const taskId = job.macroTaskId;
  if (taskId === undefined) return;
  context.timing.set(job.id, taskId);
  try {
    await context.tasks.startTimer(taskId);
    span.set('agent.job.timer', 'started');
  } catch (error) {
    span.set('agent.job.timer', 'start_failed');
    await context.log.event(laterLog, {
      timer_start: job.id,
      error: String(error),
    });
  }
};

/**
 * Stops a run's timer as the run ends (done, failed, paused, waiting on a
 * person), when it is still on the job's task, and times the newest other
 * timed run instead, if one is still going.
 */
const stopTiming = async (
  context: Pick<Runner, 'tasks' | 'timing' | 'log'>,
  span: TraceSpan,
  job: Digest
): Promise<void> => {
  const taskId = context.timing.get(job.id);
  if (taskId === undefined) return;
  context.timing.delete(job.id);
  try {
    const stopped = await context.tasks.stopTimer(taskId);
    span.set('agent.job.timer_stop', stopped);
    const next = [...context.timing.values()].at(-1);
    if (stopped === 'stopped' && next !== undefined)
      await context.tasks.startTimer(next);
  } catch (error) {
    span.set('agent.job.timer_stop', 'failed');
    await context.log.event(laterLog, {
      timer_stop: job.id,
      error: String(error),
    });
  }
};

/** One run of a job: claimed, woken for, watched for going quiet, and settled however it ends. */
const runJob = async (
  context: Running,
  job: Digest,
  depth: number,
  /** What the run is asked, from the job as it was before this run claimed it. */
  asked: string
): Promise<void> => {
  const { trace, clock } = context;
  await trace(
    taskSpan,
    async (span) => {
      span.set('agent.task_id', job.id);
      span.set('agent.job.attempt', job.attempts);
      span.set('agent.job.priority', job.priority);
      span.set('agent.job.computer', job.computer);
      span.set('agent.job.queue_depth', depth);
      span.set(
        'agent.job.pickup_ms',
        Math.max(
          0,
          clock.now().epochMilliseconds -
            Temporal.Instant.from(job.queuedAt).epochMilliseconds
        )
      );
      await scheduleQuietCheck(context, job.id, quietAfter);
      // The wake asked this is the job's: a message in its thread finds it.
      await context.steer.running.expect(asked, steerJobOf(job));
      context.status.signal({ kind: 'job', label: job.label });
      await startTiming(context, span, job);
      const restoresBefore = context.restores.count;
      // A wake called off (`cancelJob`) ends however its brain ends it; the
      // cancel on the digest decides how the job ends (`settle`).
      const woke = await context
        .wake(asked)
        .catch(
          (error: unknown): Woke => ({ kind: 'failed', error: String(error) })
        )
        .finally(() => context.status.jobEnded());
      // The run is over however it ended: its time is logged on the task.
      await stopTiming(context, span, job);
      // Its wake is over. A filing left behind only names a request no wake
      // is asked again; it is logged, and the run still settles.
      await context.steer.running.unexpect(asked).catch((error: unknown) => {
        span.set('agent.job.unfile_failed', true);
        return context.log.event(laterLog, {
          unfile: job.id,
          error: String(error),
        });
      });
      recordOutcome(span, 'agent.schedule', woke);
      const ending = wokeAs(woke);
      if (ending === 'credits') {
        // Out of AI credits: the job waits in its place for credits to come
        // back (`usage.restored`); the owner and whoever asked are told.
        const held = await hold(context, job.id, restoresBefore);
        span.set('agent.job.status', held?.status ?? 'missing');
        return;
      }
      const after = await settle(context, job.id, ending);
      span.set('agent.job.status', after?.status ?? 'missing');
      if (after?.status === 'cancelled') {
        // Called off: no run answers what reached it, and nothing is said.
        // Its unread messages are set aside, never dropped; the work log
        // says who stopped it.
        await context.steer.notes.orphan(job.id).catch((error: unknown) =>
          context.log.event(laterLog, {
            orphans: job.id,
            error: String(error),
          })
        );
        await context.logCancelled(after);
        return;
      }
      // Finished with messages for it unread: a run of its own answers them.
      // A job waiting on a person keeps them for its next run.
      if (after !== undefined && finished(after))
        await answerOrphans(steerJobOf(after), context).catch((error) =>
          context.log.event(laterLog, {
            orphans: job.id,
            error: String(error),
          })
        );
      if (after?.run?.fallback?.status === 'failed')
        span.fail?.('final_not_delivered');
    },
    job.traceparent
  );
};

/**
 * Starts what is due, up to the pool's size, the most urgent and then the
 * oldest first, one computer job at a time (`picks`). Each run goes on by
 * itself; its end looks again. If a look is already under way, it looks
 * once more when done instead. Due jobs left waiting say why on the job.
 */
export const runNext = async (context: Running): Promise<void> => {
  const { jobs, clock, boot, pool: jobPool } = context;
  if (jobPool.picking) {
    jobPool.again = true;
    return;
  }
  jobPool.picking = true;
  try {
    do {
      jobPool.again = false;
      const { digests } = await jobs.list();
      // A run of this boot on record as running that this process isn't
      // running is one whose end went wrong: it ends now, failed, or it
      // would hold its place until a restart.
      const stale = digests.filter(
        (digest) =>
          digest.status === 'running' &&
          digest.run?.bootId === boot.bootId &&
          !jobPool.running.has(digest.id)
      );
      for (const { id } of stale) await settle(context, id, 'failed');
      if (stale.length > 0) {
        jobPool.again = true;
        continue;
      }
      const hold = await context.holds();
      const chosen = picks(digests, clock.now(), boot.bootId, {
        size: jobPool.size,
        held: hold !== undefined,
      });
      for (const digest of digests) {
        const why = chosen.waiting.get(digest.id);
        if (digest.status !== 'queued' || digest.waiting === why) continue;
        const after = await jobs.change(digest.id, (now) =>
          now === undefined ? undefined : waited(now, why, clock.now())
        );
        if (after !== undefined) ask(context, after, 'waiting', false);
      }
      const depth = digests.filter(({ status }) => status === 'queued').length;
      for (const job of chosen.start) {
        // In the pool before its claim: a cancel that finds the job running
        // always finds the run to call off.
        const run = jobRun();
        jobPool.running.set(job.id, run);
        const claimed = await jobs
          .change(job.id, (now) =>
            now?.status === 'queued'
              ? claim(now, boot.bootId, clock.now())
              : undefined
          )
          .catch((error: unknown) => {
            jobPool.running.delete(job.id);
            run.end();
            throw error;
          });
        // Changed under us (cancelled, say): look again.
        if (
          claimed?.status !== 'running' ||
          claimed.run?.bootId !== boot.bootId
        ) {
          jobPool.running.delete(job.id);
          run.end();
          jobPool.again = true;
          continue;
        }
        ask(context, claimed, 'started', false);
        void trackMaintenanceTask(async () => {
          try {
            await runJob(context, claimed, depth, runRequest(job));
          } catch (error) {
            await context.log.event(laterLog, {
              job: claimed.id,
              error: String(error),
            });
            // Whatever threw, the run is over: it never holds its place.
            await settle(context, claimed.id, 'failed').catch(
              (failure: unknown) =>
                context.log.event(laterLog, {
                  job: claimed.id,
                  settle: String(failure),
                })
            );
          } finally {
            jobPool.running.delete(claimed.id);
            run.end();
            kick(context);
          }
        });
      }
    } while (jobPool.again);
  } finally {
    jobPool.picking = false;
  }
};

/** Starts `runNext` without waiting on it, so a handler never holds its source for a whole run. */
export const kick = (context: Running): void => {
  void trackMaintenanceTask(async () => {
    try {
      await runNext(context);
    } catch (error) {
      await context.log.event(laterLog, { run_next: String(error) });
    }
  });
};

/**
 * A running job's quiet check: one that has shown no sign of life for a
 * while is reported as quiet, so silence is never mistaken for work, and
 * checked again later. A run of another boot, or one that is over, needs no
 * check.
 */
export const checkQuiet = async (
  context: Runner,
  name: string
): Promise<'gone' | 'quiet' | 'active'> => {
  const { jobs, post, clock, schedules, trace, boot } = context;
  const jobId = name.slice(quietPrefix.length);
  return trace(quietSpan, async (span) => {
    span.set('agent.task_id', jobId);
    const digest = await jobs.read(jobId);
    if (digest?.status !== 'running' || digest.run?.bootId !== boot.bootId) {
      await schedules.remove(name);
      span.set('agent.task.quiet_verdict', 'gone');
      return 'gone';
    }
    const now = clock.now();
    const since = lastActivity(digest);
    const quietFor = since === undefined ? undefined : now.since(since);
    if (
      quietFor === undefined ||
      Temporal.Duration.compare(quietFor, quietAfter) < 0
    ) {
      await scheduleQuietCheck(
        context,
        jobId,
        quietFor === undefined ? quietAfter : quietAfter.subtract(quietFor)
      );
      span.set('agent.task.quiet_verdict', 'active');
      return 'active';
    }
    const notice = await deliver(
      post,
      digest,
      quietText(digest.label, Math.round(quietFor.total('minutes')))
    );
    span.set('agent.task.quiet_notice', notice.status);
    await jobs.change(jobId, (current) =>
      current?.run === undefined
        ? undefined
        : {
            ...current,
            run: { ...current.run, quietNoticeAt: isoText(now) },
            updatedAt: isoText(now),
          }
    );
    await scheduleQuietCheck(context, jobId, quietAgain);
    span.set('agent.task.quiet_verdict', 'quiet');
    return 'quiet';
  });
};

/**
 * After a restart: runs that were going under the boot before were cut off.
 * Each goes back to its place in line to pick up from its reports, or, once
 * it has had its runs, fails, and whoever waits is told.
 */
export const recover = async (
  context: Runner,
  started: Pick<Started, 'bootId'>
): Promise<number> => {
  const { jobs, clock, trace } = context;
  return trace(recoverSpan, async (span) => {
    const { digests } = await jobs.list();
    const cut = interrupted(digests, started.bootId);
    span.set('agent.job.interrupted', cut.length);
    for (const { id } of cut) {
      const after = await close(context, id, (digest) => {
        if (
          digest.status !== 'running' ||
          digest.run?.bootId === started.bootId
        )
          return undefined;
        // A line said for it before the restart may have got through:
        // never say another over it.
        const said = digest.run?.fallback?.status === 'pending';
        // A run that gave its final word, or ended on a blocker someone
        // can answer, was over in all but its bookkeeping.
        const outcome = endingOf(digest, 'failed');
        // Its final word decides even when it was "failed": whoever asked
        // has had their answer, and the job is never run again.
        if (outcome !== 'failed' || finalOf(digest) !== undefined) {
          const say = said ? undefined : lineFor(digest, outcome, 'failed');
          return {
            next: ended(digest, outcome, clock.now()),
            ...(say === undefined ? {} : { say }),
          };
        }
        const next = lost(digest, clock.now());
        return next.status === 'failed' && !said
          ? { next, say: fallbackText(digest.label, 'lost') }
          : { next };
      });
      // Called off before the restart: it ends cancelled, never runs again.
      if (after?.status === 'cancelled') await context.logCancelled(after);
    }
    return cut.length;
  });
};

/**
 * A person's message that answers a blocked job resumes it, without asking
 * a model: a reply in the blocker's thread, or a message in the
 * conversation of the only job blocked there. It keeps its place in line.
 */
export const resumeOn = async (
  context: Runner,
  incoming: Pick<Incoming, 'channelId' | 'entry'>
): Promise<Digest | undefined> => {
  const { jobs, clock, trace } = context;
  const { digests } = await jobs.list();
  const message = {
    channelId: incoming.channelId,
    messageId: incoming.entry.id,
    at: incoming.entry.at,
    ...(incoming.entry.thread === null ? {} : { root: incoming.entry.thread }),
  };
  const found = matchAnswer(digests, message);
  if (found.kind !== 'resume') return undefined;
  return trace(resumeSpan, async (span) => {
    span.set('agent.task_id', found.job.id);
    span.set('agent.job.resume.match', found.match);
    // Blocked: back in line now. Still running on the blocker (its run is
    // ending): the answer is kept, and its end puts it back in line.
    const after = await jobs.change(found.job.id, (now) => {
      // Checked again under the lock: a run that posted a new blocker since
      // the listing is waiting on a different question.
      if (now === undefined) return undefined;
      const still = matchAnswer([now], message);
      if (still.kind !== 'resume' || now.blocker?.at !== found.job.blocker?.at)
        return undefined;
      return now.status === 'blocked'
        ? resumed(now, incoming.entry.id, clock.now())
        : now.status === 'running'
          ? answeredWhileRunning(now, incoming.entry.id, clock.now())
          : undefined;
    });
    const took = after?.answers.some(
      ({ messageId }) => messageId === incoming.entry.id
    );
    span.set(
      'agent.job.resume.status',
      took === true ? (after?.status ?? 'missing') : 'stale'
    );
    if (took !== true) return undefined;
    ask(context, found.job, 'resumed', true);
    return after;
  });
};

/**
 * Answers a conversation a reply run left unanswered, as a job of its own
 * at the front of the line (someone is waiting). Its messages stay waiting
 * until the rescue is saved: one that fails to be is asked again after a
 * restart, not forgotten.
 */
export const rescue = async (
  conversation: Conversation,
  {
    work,
    history,
  }: Pick<LaterContext, 'work'> & {
    readonly history: Pick<History, 'answered'>;
  }
): Promise<void> => {
  const last = conversation.messages.at(-1);
  if (last === undefined) return;
  await work.start({
    task: rescueTask(conversation, 'failed'),
    label: rescueLabel,
    channelId: conversation.channelId,
    root: threadOf(last),
  });
  await history.answered(
    conversation.channelId,
    conversation.messages.map(({ id }) => id)
  );
};

/**
 * What changed among the digests since the runner last looked, as commits
 * to ask for: a job handed over, a report, a status change. The runner's own
 * changes ask for theirs where they are made; asking twice only joins a
 * batch.
 */
export const changesSince = (
  seen: Map<string, string>,
  digests: readonly Digest[]
): readonly Change[] => {
  const changes = digests.flatMap((digest): readonly Change[] => {
    const before = seen.get(digest.id);
    seen.set(digest.id, digest.updatedAt);
    if (before === digest.updatedAt) return [];
    const latest = digest.reports.at(-1);
    const what =
      before === undefined
        ? 'handed over'
        : latest !== undefined && latest.at === digest.updatedAt
          ? `${latest.kind} reported`
          : digest.status;
    return [{ what, job: digest.label, urgent: true }];
  });
  const present = new Set(digests.map(({ id }) => id));
  for (const id of seen.keys()) if (!present.has(id)) seen.delete(id);
  return changes;
};

/**
 * Brings each job's Macro task level with the job: its status, and the
 * final word as a comment once the job ends. A write that fails is logged
 * and tried again at the next change or scan.
 */
export const syncTasks = async (
  context: Pick<
    Runner,
    'tasks' | 'synced' | 'log' | 'jobs' | 'clock' | 'commits'
  >,
  digests: readonly Digest[]
): Promise<void> => {
  const { tasks, synced, log } = context;
  for (const listed of digests) {
    const taskId = listed.macroTaskId;
    if (taskId === undefined) continue;
    const before = synced.get(listed.id);
    try {
      // A queued job takes the priority its owner gave its task in Macro:
      // a change there since the job last set it wins.
      const digest = await adoptPriority(context, listed, taskId, before);
      // Taken from the task: the task has it already.
      const level =
        before === undefined || digest === listed
          ? before
          : { ...before, priority: taskPriorityOf(digest.priority) };
      const work = taskWork(digest, level);
      if (work.status !== undefined) await tasks.setStatus(taskId, work.status);
      if (work.priority !== undefined)
        await tasks.setPriority(taskId, work.priority);
      if (work.comment !== undefined) await tasks.comment(taskId, work.comment);
      synced.set(digest.id, {
        status: taskStatusOf(digest),
        priority: taskPriorityOf(digest.priority),
        commented: (before?.commented ?? false) || work.comment !== undefined,
      });
    } catch (error) {
      await log.event(laterLog, { task_sync: listed.id, error: String(error) });
    }
  }
};

/** A queued job, with the priority its task was given in Macro if that changed since the job last set it. */
const adoptPriority = async (
  {
    tasks,
    jobs,
    clock,
    commits,
  }: Pick<Runner, 'tasks' | 'jobs' | 'clock' | 'commits'>,
  digest: Digest,
  taskId: string,
  synced: Synced | undefined
): Promise<Digest> => {
  if (digest.status !== 'queued' || synced?.priority === undefined)
    return digest;
  const now = await tasks.priority(taskId);
  if (now === undefined || now === synced.priority) return digest;
  const priority = jobPriorityOf(now);
  const after = await jobs.change(digest.id, (current) =>
    current === undefined || current.priority === priority
      ? undefined
      : { ...current, priority, updatedAt: isoText(clock.now()) }
  );
  if (after !== undefined) ask({ commits }, after, 'reprioritized', false);
  return after ?? digest;
};

/** At boot: the tasks of jobs that ended before were brought level then. */
export const seedSynced = (
  synced: Map<string, Synced>,
  digests: readonly Digest[]
): void => {
  for (const digest of digests)
    if (finished(digest))
      synced.set(digest.id, {
        status: taskStatusOf(digest),
        priority: taskPriorityOf(digest.priority),
        commented: true,
      });
};

/**
 * What a boot does before any job runs: settle runs the restart cut off,
 * and bring the Macro tasks level. Until it has
 * all worked, it stays pending and the scan tries it again, so a run cut
 * off is never left on record as running.
 */
export const startUp = async (
  context: Running & {
    readonly startup: { pending?: Pick<Started, 'bootId'> };
  }
): Promise<void> => {
  const started = context.startup.pending;
  if (started === undefined) return;
  try {
    await ensureScan(context.schedules);
    // A run the restart cut off left its timer running: stop it (one past
    // Macro's limit, whose end is unknown, is thrown away).
    const dangling = await context.tasks.stopTimer(undefined);
    if (dangling !== 'none')
      await context.log.event(laterLog, { timer_dangling: dangling });
    await recover(context, started);
    // What is on disk now is what the runner has seen.
    const { digests } = await context.jobs.list();
    changesSince(context.seen, digests);
    seedSynced(context.synced, digests);
    context.startup.pending = undefined;
    await syncTasks(context, digests);
  } catch (error) {
    await context.log.event(laterLog, { startup: String(error) });
    return;
  }
  kick(context);
};

/** Makes sure the standing scan exists, leaving it alone if it does. */
export const ensureScan = async (
  schedules: Pick<Schedules, 'set' | 'list' | 'pause'>
): Promise<void> => {
  await ensureInternal(schedules, scanSchedule, {
    every: scanEvery,
    why: 'Runs the next job if a change to the job files went unseen.',
  });
};

export const laterHandlers = (
  chat: ReturnType<typeof chatSources>,
  clock: { readonly sources: { readonly schedules: Source<Fired> } },
  boot: { readonly sources: { readonly started: Source<Started> } },
  digests: Source<void>
) =>
  behavior<
    LaterContext &
      Runner & {
        readonly restores: Restores;
        readonly history: Pick<History, 'answered'>;
        readonly config: { readonly me: string };
        readonly startup: { pending?: Pick<Started, 'bootId'> };
      }
  >()
    .use(chat)
    .source({
      schedules: clock.sources.schedules,
      started: boot.sources.started,
      digests,
    })
    // A reply run died before answering: a job of its own answers instead, so nobody is left waiting.
    .on((sources) => sources.unanswered, rescue)
    // Boot: settle what a restart cut off, then run what is due.
    .on(
      (sources) => sources.started,
      async (started, context) => {
        context.startup.pending = started;
        await startUp(context);
      }
    )
    // A digest changed (a job handed over, a report from a script): run what is due.
    .on(
      (sources) => sources.digests,
      async (_changed, context) => {
        const { digests } = await context.jobs.list();
        for (const change of changesSince(context.seen, digests))
          context.commits.soon(change);
        kick(context);
        await syncTasks(context, digests);
      }
    )
    // A person's answer to a blocked job resumes it.
    .on(
      (sources) => sources.messages,
      async (incoming, context) => {
        if (incoming.entry.sender_id === context.config.me) return;
        try {
          if ((await resumeOn(context, incoming)) !== undefined) kick(context);
        } catch (error) {
          await context.log.event(laterLog, { resume: String(error) });
        }
      }
    )
    // The scan, and checks on running jobs that may have gone quiet.
    .on(
      (sources) => sources.schedules,
      async (fired, context) => {
        if (fired.name === scanSchedule) {
          // A boot whose recovery failed (the disk, say) tries again.
          if (context.startup.pending !== undefined) await startUp(context);
          // A change the watch missed (a script's) is committed here too.
          const { digests } = await context.jobs.list();
          for (const change of changesSince(context.seen, digests))
            context.commits.soon(change);
          kick(context);
          await syncTasks(context, digests);
          return;
        }
        if (!fired.name.startsWith(quietPrefix)) return;
        try {
          await checkQuiet(context, fired.name);
        } catch (error) {
          await context.log.event(laterLog, {
            quiet_check: fired.name,
            error: String(error),
          });
        }
      }
    );

/**
 * Every wake knows what it has handed itself and where each stands, so it
 * can say what is going on, and doesn't hand over the same task twice.
 */
export const showTasks: Section<Pick<LaterContext, 'work'>> = async (
  { add },
  { work }
) => {
  add(fill(tasksText, { tasks: await work.inFlight() }));
};
