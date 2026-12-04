/**
 * Later: work that shouldn't happen in the run that noticed it. A reply run
 * and a call only talk, so anything longer is handed here as a job, and the
 * agent is woken for it on its own, with time to do it, and reports back
 * where it was asked. A job is a digest in the agent's repository
 * (`jobs/file.ts`, `.jobs/<id>.md`): it survives a restart and a
 * lost computer, can be handed over from any process, and says what the
 * person waiting on it has been told. One job runs at a time; the rest wait
 * their turn in order.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { passthrough, type Trace } from '../../agent/trace.ts';
import type { Acknowledged, Work, WorkRequest } from '../../contracts.ts';
import { fill } from '../../prompt/fill.ts';
import { AlreadyAnswered } from '../chat/receipts.ts';
import type { Committer } from '../heartbeat/committer.ts';
import type { IssuesContext } from '../issues/context.ts';
import { type Filed, fileIssue, type IssueCategory } from '../issues/wire.ts';
import {
  acknowledged,
  type CancelReason,
  created,
  type Delivery,
  type Digest,
  finalOf,
  finished,
  type Priority,
  queuePosition,
  type Report,
  reported,
  resumed,
  statusText,
} from '../jobs/digest.ts';
import { shouldPost } from '../jobs/reports.ts';
import type { JobStore } from '../jobs/store.ts';
import type { JobTasks } from '../jobs/tasks.ts';
import { type CancelJob, type CancelStatus, checkedReason } from './cancel.ts';
import noReport from './no-report.md' with { type: 'text' };
import reportText from './report.md' with { type: 'text' };
import reportThread from './report-thread.md' with { type: 'text' };
import taskText from './task.md' with { type: 'text' };
import { taskBody, taskTitle } from './task-text.ts';

/** Posts a line where a job reports: its thread, or the conversation. Resolves to the posted message's id. */
export type Post = (
  where: { readonly channelId: string; readonly root?: string },
  text: string
) => Promise<{ readonly messageId: string }>;

export type LaterContext = {
  readonly work: Work;
  readonly jobs: JobStore;
  readonly post: Post;
  readonly clock: Clock;
  /** The running agent's boot id, from its boot record; undefined when there is none to read. */
  readonly agentBoot: () => Promise<string | undefined>;
  /** Calls a job off: in the agent's process itself, from any other over the relay (`cancel.ts`). */
  readonly cancels: CancelJob;
};

/** The span of a job's hand-over; the run that does it is `agent.task`, its child. */
export const queueSpan = 'agent.task.queue';

/** Posts a line where a job reports, if it reports anywhere, and says whether it got there. Never throws. */
export const deliver = async (
  post: Post,
  digest: Pick<Digest, 'asker'>,
  text: string
): Promise<Delivery> => {
  if (digest.asker === undefined) return { status: 'none' };
  try {
    const { messageId } = await post(
      {
        channelId: digest.asker.channelId,
        ...(digest.asker.root === undefined ? {} : { root: digest.asker.root }),
      },
      text
    );
    return { status: 'posted', messageId };
  } catch (error) {
    // A reply run that already answered there: that answer was the one.
    if (error instanceof AlreadyAnswered) return { status: 'none' };
    return { status: 'failed' };
  }
};

/** What the agent is asked when a job's turn comes. It must stand alone: the run that handed it over is gone. */
export const request = (
  { task, channelId, root }: WorkRequest,
  id: string
): string =>
  fill(taskText, {
    task,
    report:
      channelId === undefined
        ? fill(noReport)
        : fill(reportText, {
            channelId,
            thread: root === undefined ? '' : fill(reportThread, { root }),
          }),
    id,
  });

/** Jobs as digests that the agent's process runs one at a time. */
export const later = ({
  jobs,
  clock,
  id,
  post,
  trace = passthrough,
  queued = () => {},
  tasks,
}: {
  readonly jobs: Pick<JobStore, 'change' | 'list'>;
  readonly clock: Clock;
  /** A name no job has had before. */
  readonly id: () => string;
  readonly post: Post;
  /** Spans: a job's hand-over, whose trace the run that does it joins. */
  readonly trace?: Trace;
  /** Says a job was saved, in this process: the agent's own starts it at once. */
  readonly queued?: () => void;
  /** Makes the Macro task a job someone asked for is tracked by. */
  readonly tasks?: Pick<JobTasks, 'create'>;
}): Work => ({
  // In the trace of whatever handed it over (a reply run's script, a call),
  // which the run that does it joins through the digest's traceparent.
  start: (asked) =>
    trace(queueSpan, async (span) => {
      const jobId = id();
      span.set('agent.task_id', jobId);
      span.set('agent.task.reports_back', asked.channelId !== undefined);
      if (asked.channelId !== undefined)
        span.set('chat.channel_id', asked.channelId);
      const traceparent = span.traceparent();
      const digest = created({
        id: jobId,
        label: taskTitle(asked.label),
        request: request(asked, jobId),
        ...(asked.channelId === undefined
          ? {}
          : {
              asker: {
                channelId: asked.channelId,
                ...(asked.root === undefined ? {} : { root: asked.root }),
              },
            }),
        now: clock.now(),
        ...(traceparent === undefined ? {} : { traceparent }),
        ...(asked.priority === undefined ? {} : { priority: asked.priority }),
        ...(asked.computer === undefined ? {} : { computer: asked.computer }),
      });
      // Saved first: only then may anyone be told the agent is on it.
      await jobs.change(jobId, () => digest);
      queued();
      const ack: Delivery =
        asked.ack === undefined
          ? { status: 'none' }
          : await deliver(post, digest, asked.ack);
      // The job is handed over either way: a digest that missed the
      // acknowledgement is only less informative, and is said on the span.
      if (ack.status !== 'none')
        try {
          await jobs.change(jobId, (now) =>
            now === undefined ? undefined : acknowledged(now, ack, clock.now())
          );
        } catch {
          span.set('agent.task.ack_unrecorded', true);
        }
      // Someone asked: the work is a Macro task of the teammate's own. A
      // task that can't be made leaves the job as it is, said on the span.
      if (tasks !== undefined && asked.channelId !== undefined)
        try {
          const taskId = await tasks.create(
            taskTitle(asked.label),
            taskBody(asked.task)
          );
          await jobs.change(jobId, (now) =>
            now === undefined
              ? undefined
              : {
                  ...now,
                  macroTaskId: taskId,
                  updatedAt: clock.now().toString(),
                }
          );
          span.set('agent.job.macro_task', true);
        } catch {
          span.set('agent.job.macro_task', false);
        }
      const result: Acknowledged =
        ack.status === 'posted'
          ? 'posted'
          : ack.status === 'failed'
            ? 'failed'
            : 'none';
      span.set('agent.task.ack', result);
      return { id: jobId, ack: result };
    }),
  inFlight: async () => {
    const { digests, invalid } = await jobs.list();
    return [
      statusText(digests, clock.now()),
      // Someone's record: shown with why, never run, never overwritten.
      ...invalid.map(
        ({ id, error }) =>
          `- job file .jobs/${id}.md can't be read, so it isn't run: ${error}. Fix the file so it is a job again.`
      ),
    ].join('\n');
  },
});

/**
 * Hands yourself a task to do in a run of its own, and returns its id at
 * once. A few tasks run at once, the most urgent first, and only one of
 * them on the computer: a task handed over when that is full waits its
 * turn, and `listLater` says where it is in line and why it waits.
 *
 * Use it for anything longer than a few quick reads, first, before looking
 * anything up, and for anything on your computer (the browser, a CAPTCHA,
 * the desktop): a reply run or a call only talks, and is ended after a few
 * minutes. `task` must stand alone (what was asked, by whom, the facts you
 * already have, what done looks like), because the run that does it won't
 * remember this one. `label` is the task's title: a short imperative about
 * the work, naming people by first name ("Ask Bo about leaving calls when
 * alone"). With `channelId`, and `root` for a thread, the run reports back
 * there, and `ack` is required: the line saying you're on it (or that it is
 * next, after what you are doing now), which is posted there for you only
 * once the task is saved. Don't post your own: a reply run answers once, so
 * a post of yours after it is refused, and an ack after yours is not posted.
 * `ack` in the result says whether it got there ('none' when you had
 * already answered there). Handing over several tasks in one place, name
 * them all in the first one's `ack`: only that one is posted.
 * `priority` is urgent, high, normal (the default) or low; urgent goes
 * first but never stops a running task. Set `computer: true` for anything
 * on your computer (the browser, a CAPTCHA, the desktop): only one such
 * task runs at a time.
 */
export const doLater = async (
  { work }: Pick<LaterContext, 'work'>,
  asked: {
    readonly task: string;
    readonly label: string;
    readonly channelId?: string;
    readonly root?: string;
    readonly ack?: string;
    readonly priority?: Priority;
    readonly computer?: boolean;
  }
): Promise<{ readonly id: string; readonly ack: Acknowledged }> => {
  if (asked.task.trim() === '') throw new Error('task: empty');
  if (asked.label.trim() === '') throw new Error('label: empty');
  if (asked.channelId !== undefined && (asked.ack ?? '').trim() === '')
    throw new Error(
      "ack: required with channelId: the line saying you're on it"
    );
  return work.start({
    ...asked,
    ...(asked.ack === undefined ? {} : { ack: asked.ack.trim() }),
  });
};

/** The tasks you have handed yourself: running, waiting in line, blocked on someone, or just finished, with the latest update of each, as text. */
export const listLater = ({
  work,
}: Pick<LaterContext, 'work'>): Promise<string> => work.inFlight();

const report = async (
  { jobs, post, clock }: Pick<LaterContext, 'jobs' | 'post' | 'clock'>,
  taskId: string,
  kind: Report['kind'],
  text: string,
  outcome?: 'done' | 'failed',
  /** Posted even inside the ten minutes since the last update: a line said by code around a long step. */
  always = false
): Promise<{ readonly delivery: Delivery['status'] }> => {
  const line = text.trim();
  if (line === '') throw new Error('text: empty');
  const at = clock.now().toString();
  const entry = {
    kind,
    text: line,
    ...(outcome === undefined ? {} : { outcome }),
    at,
  };
  // Decided and put on record under the job's lock: two finals can't both
  // pass the check. On record before it is posted: if the answer is never
  // recorded, the run's end knows it may have got through.
  const decided = { post: true };
  const before = await jobs.change(taskId, (digest) => {
    if (digest === undefined) throw new Error(`taskId: no task ${taskId}`);
    if (finalOf(digest) !== undefined || finished(digest))
      throw new Error(`${taskId} is already finished`);
    // A milestone after an answer is news: compare with what was said since
    // the last answer only. A blocker said again word for word is not, even
    // after one: the message that resumed the job wasn't an answer to it
    // (any message in its conversation resumes it), so it is kept back and
    // the job waits on the post it repeats.
    const since = digest.answers.at(-1)?.at;
    const earlier =
      since === undefined || kind === 'blocker'
        ? digest.reports
        : digest.reports.filter(
            ({ at: when }) =>
              Temporal.Instant.compare(
                Temporal.Instant.from(when),
                Temporal.Instant.from(since)
              ) > 0
          );
    // A line said by code skips the ten-minute rule, but never repeats the
    // last line posted word for word (a solve retried in a loop, say).
    const lastPosted = earlier
      .filter(({ delivery }) => delivery.status === 'posted')
      .at(-1);
    decided.post = always
      ? !(lastPosted?.kind === kind && lastPosted.text === line)
      : shouldPost(kind, line, earlier, clock.now());
    return reported(
      digest,
      {
        ...entry,
        delivery: { status: decided.post ? 'pending' : 'coalesced' },
      },
      clock.now()
    );
  });
  if (!decided.post || before === undefined) return { delivery: 'coalesced' };
  const delivery = await deliver(post, before, line);
  await jobs.change(taskId, (digest) =>
    digest === undefined
      ? undefined
      : reported(digest, { ...entry, delivery }, clock.now())
  );
  return { delivery: delivery.status };
};

/**
 * What stops a task: a person's answer (`needsPerson`), or Macro or a site
 * outside it, by the issue category that says how (`IssueCategory`).
 */
export type BlockerCause = 'needsPerson' | IssueCategory;

/** A report on a task under way: a milestone, or a blocker with its cause. */
export type ProgressReport = {
  readonly taskId: string;
  readonly text: string;
} & (
  | { readonly kind: 'milestone' }
  | { readonly kind: 'blocker'; readonly cause: 'needsPerson' }
  | {
      readonly kind: 'blocker';
      readonly cause: IssueCategory;
      readonly whatITried: string;
      readonly capability?: string;
    }
);

/** Whether a report reached whoever waits, and what came of a blocker reported to Macro. */
export type Progressed = {
  readonly delivery: Delivery['status'];
  readonly reported?: Filed['outcome'];
};

/**
 * Tells whoever is waiting on a task you're doing where it stands, in a
 * plain line: kind "blocker" for something you can't get past on your own
 * (it is always posted), or "milestone" for progress worth knowing (posted
 * at most every ten minutes; one sooner is kept and not posted). When you
 * need a person's answer to go on, report the blocker and end the run
 * without finishTask: the task waits, and starts again with their answer
 * when they reply. `delivery` says whether it reached them.
 *
 * A blocker says what stops you as `cause`: `needsPerson` when a person's
 * answer gets you past it; when Macro is broken, or a site outside it
 * blocks you, the issue category that says how (as `reportIssue` takes
 * it), with `whatITried`: Macro's engineers are told at once, with this
 * task's trace, and your owner hears that they were (`reported`).
 */
export const reportProgress = async (
  context: Pick<LaterContext, 'jobs' | 'post' | 'clock'> &
    Pick<IssuesContext, 'issues'>,
  input: ProgressReport
): Promise<Progressed> => {
  const posted = await report(context, input.taskId, input.kind, input.text);
  if (input.kind === 'milestone' || input.cause === 'needsPerson')
    return posted;
  const digest = (await context.jobs.list()).digests.find(
    ({ id }) => id === input.taskId
  );
  const filed = await fileIssue(
    context.issues,
    {
      summary: input.text,
      category: input.cause,
      whatIWasDoing: `A task of mine: ${digest?.label ?? input.taskId}`,
      whatITried: input.whatITried,
      ...(input.capability === undefined
        ? {}
        : { capability: input.capability }),
    },
    'blocker'
  );
  return { ...posted, reported: filed.outcome };
};

/**
 * Ends a task you're doing with your final word to whoever asked: the
 * result, or why it couldn't be done. Exactly once per task. `delivery`
 * says whether it reached them; if it is "failed", say so in your notes.
 */
export const finishTask = (
  context: Pick<LaterContext, 'jobs' | 'post' | 'clock'>,
  {
    taskId,
    outcome,
    text,
  }: {
    readonly taskId: string;
    readonly outcome: 'done' | 'failed';
    readonly text: string;
  }
): Promise<{ readonly delivery: Delivery['status'] }> =>
  report(context, taskId, 'final', text, outcome);

/**
 * Tells whoever waits on the task under way a line from a function it called,
 * not from the run's own words: a long step (a CAPTCHA solve) says when it
 * starts and how it went, so the wait is never silent. It is a milestone that
 * skips the ten-minute rule (the rule is for the run's own updates), though
 * never a repeat of the last line posted. One task runs at a time, so the
 * running agent's one is the caller's; with none (a shell), there is nobody to
 * tell and `delivery` is "none".
 */
export const tellRunningTask = async (
  context: Pick<LaterContext, 'jobs' | 'post' | 'clock' | 'agentBoot'>,
  text: string
): Promise<{ readonly delivery: Delivery['status'] }> => {
  const bootId = await context.agentBoot();
  if (bootId === undefined) return { delivery: 'none' };
  const { digests } = await context.jobs.list();
  // A run of an earlier boot was cut off by a restart, though it stays on
  // record as running until this boot settles it: it is nobody's now.
  const running = digests.find(
    (digest) => digest.status === 'running' && digest.run?.bootId === bootId
  );
  if (running === undefined) return { delivery: 'none' };
  return report(context, running.id, 'milestone', text, undefined, true);
};

/**
 * Resumes a blocked task you name with a person's answer. Use it when more
 * than one of your tasks waits in a conversation and their message doesn't
 * say which by its thread (a reply in a blocker's thread resumes that task by
 * itself). `messageId` is their answer. Returns its place in line.
 */
export const resumeJob = async (
  {
    jobs,
    clock,
    commits,
  }: Pick<LaterContext, 'jobs' | 'clock'> & {
    readonly commits: Pick<Committer, 'soon'>;
  },
  { taskId, messageId }: { readonly taskId: string; readonly messageId: string }
): Promise<{ readonly place: number }> => {
  const after = await jobs.change(taskId, (now) => {
    if (now === undefined) throw new Error(`taskId: no task ${taskId}`);
    if (now.status !== 'blocked')
      throw new Error(`${taskId} is ${now.status}, not blocked`);
    return resumed(now, messageId, clock.now());
  });
  if (after !== undefined)
    commits.soon({ what: 'resumed', job: after.label, urgent: true });
  const { digests } = await jobs.list();
  return { place: queuePosition(digests, taskId) ?? 1 };
};

/**
 * Calls off one of your tasks for good (`taskId`, as `doLater` returned it
 * or `listLater` shows it): one waiting its turn or on a person never runs,
 * and a running one is stopped where it is. `reason.by` is who called it
 * off: "owner" for your owner, or whoever asked for the task, telling you
 * to stop it; "agent" when you decide to yourself; "call" when someone on a
 * call asks, with `reason.note` their name as they are called (never an
 * id). Otherwise `note` is why, in a few words, if you have one. It posts
 * nothing: say what you need to where it belongs yourself, before you call
 * it. Your Macro task for it is canceled, and your work log says who
 * stopped it.
 *
 * `status`: "cancelled" (its run stopped), "stopping" (told to stop, still
 * ending), "notRunning" (nothing was running it; now it never will), or
 * "alreadyFinished" (it had ended; nothing changed). Calling off the task
 * you are doing yourself ends your run as it returns ("stopping"): do it
 * last.
 */
export const cancelJob = async (
  { cancels }: Pick<LaterContext, 'cancels'>,
  { taskId, reason }: { readonly taskId: string; readonly reason: CancelReason }
): Promise<{ readonly status: CancelStatus }> => {
  if (taskId.trim() === '') throw new Error('taskId: empty');
  return cancels({ taskId, reason: checkedReason(reason) });
};

export const laterModule = module({
  name: 'later',
  summary:
    'Hand yourself a task to do in a run of its own, so talking and working never share a run; report on it while you do it. One task runs at a time.',
  file: import.meta.path,
  functions: {
    doLater,
    listLater,
    reportProgress,
    finishTask,
    resumeJob,
    cancelJob,
  },
});

export const laterCapabilities = behavior<
  LaterContext & IssuesContext
>().capability(laterModule);
