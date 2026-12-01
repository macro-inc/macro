/**
 * Later: work that shouldn't happen in the run that noticed it. A reply run
 * and a call only talk, so anything longer is handed here, and the agent is
 * woken for it on its own, with time to do it, and reports back where it was
 * asked. A task is a one-off schedule whose data says to wake the agent, so
 * it survives a restart and can be handed over from any process; its record
 * (`tasks.ts`) says what the person waiting on it has been told.
 */
import type { EventContext } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { passthrough, type Trace } from '../../agent/claude.ts';
import type { Acknowledged, Work, WorkRequest } from '../../contracts.ts';
import { fill } from '../../prompt/fill.ts';
import type { Job } from '../steer/running.ts';
import noReport from './no-report.md' with { type: 'text' };
import reportText from './report.md' with { type: 'text' };
import reportThread from './report-thread.md' with { type: 'text' };
import taskText from './task.md' with { type: 'text' };
import {
  type Delivery,
  finalOf,
  forTask,
  type Report,
  shouldPost,
  statusText,
  type Task,
  type Tasks,
} from './tasks.ts';

/** What every task's schedule is named with, so they can be told from other schedules. */
export const prefix = 'later-';
/** What every check on a running task's quiet is named with: never `prefix`, which is a task's. */
export const quietPrefix = 'quiet-later-';

/** How late a task may start and still run: one queued while the agent was down still runs when it is back. */
export const taskGrace = '24h';

/** Posts a line where a task reports: its thread, or the conversation. Resolves to the posted message's id. */
export type Post = (
  where: { readonly channelId: string; readonly root?: string },
  text: string
) => Promise<{ readonly messageId: string }>;

export type LaterContext = {
  readonly work: Work;
  /** The tasks whose runs are going in this process. */
  readonly running: Set<string>;
  /** What the agent's process is doing for each task (`forTask`). */
  readonly locks: Map<string, Promise<unknown>>;
  readonly tasks: Tasks;
  readonly post: Post;
  readonly clock: Clock;
};

type Needs = {
  readonly schedules: Pick<Schedules, 'set' | 'list'>;
  readonly clock: Clock;
  /** A name no task has had before. */
  readonly id: () => string;
  readonly tasks: Pick<Tasks, 'saveTask' | 'all'>;
  readonly post: Post;
  /** Spans: a task's hand-over, whose trace the run that does it joins. */
  readonly trace?: Trace;
};

/** The span of a task's hand-over; the run that does it is `agent.task`, its child. */
export const queueSpan = 'agent.task.queue';

/** Posts a line where a task reports, if it reports anywhere, and says whether it got there. Never throws. */
export const deliver = async (
  post: Post,
  task: Pick<Task, 'channelId' | 'root'>,
  text: string
): Promise<Delivery> => {
  if (task.channelId === undefined) return { status: 'none' };
  try {
    const { messageId } = await post(
      {
        channelId: task.channelId,
        ...(task.root === undefined ? {} : { root: task.root }),
      },
      text
    );
    return { status: 'posted', messageId };
  } catch {
    return { status: 'failed' };
  }
};

/** What the agent is asked when a task's turn comes. It must stand alone: the run that handed it over is gone. */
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

/** A task's firing, as far as its job goes: the schedule's name and what `start` wrote. */
const Firing = z.object({
  name: z.string().startsWith(prefix),
  data: z
    .object({
      job: z
        .object({
          label: z.string(),
          channelId: z.string().optional(),
          root: z.string().optional(),
        })
        .optional(),
    })
    .optional(),
});

/** The job a wake does, if it is a task's run; undefined for any other wake. */
export const jobOf = (event: EventContext): Job | undefined => {
  const fired = Firing.safeParse(event.payload);
  if (!fired.success) return undefined;
  const { name, data } = fired.data;
  // A task handed over before jobs were recorded is named by its schedule.
  return { taskId: name, ...(data?.job ?? { label: name }) };
};

/** Tasks as one-off schedules that wake the agent. */
export const later = ({
  schedules,
  clock,
  id,
  tasks,
  post,
  trace = passthrough,
}: Needs): Work => ({
  // In the trace of whatever handed it over (a reply run's script, a call),
  // which the run that does it joins through the schedule's traceparent.
  start: (asked) =>
    trace(queueSpan, async (span) => {
      const name = `${prefix}${id()}`;
      span.set('agent.task_id', name);
      span.set('agent.task.reports_back', asked.channelId !== undefined);
      if (asked.channelId !== undefined)
        span.set('chat.channel_id', asked.channelId);
      const traceparent = span.traceparent();
      const task: Task = {
        id: name,
        label: asked.label,
        ...(asked.channelId === undefined
          ? {}
          : { channelId: asked.channelId }),
        ...(asked.root === undefined ? {} : { root: asked.root }),
        queuedAt: isoText(clock.now()),
      };
      // The record first: a run that starts at once finds where to report.
      await tasks.saveTask(task);
      const set = await schedules.set(name, {
        at: isoText(clock.now()),
        why: asked.label,
        grace: taskGrace,
        data: {
          wake: request(asked, name),
          // Who the task is for, so a message about it can find its run.
          job: {
            label: asked.label,
            ...(asked.channelId === undefined
              ? {}
              : { channelId: asked.channelId }),
            ...(asked.root === undefined ? {} : { root: asked.root }),
          },
          ...(traceparent === undefined ? {} : { traceparent }),
        },
      });
      if (set.kind === 'invalid') throw new Error(set.error);
      // Saved: only now may anyone be told the agent is on it.
      const ack: Delivery =
        asked.ack === undefined
          ? { status: 'none' }
          : await deliver(post, task, asked.ack);
      // The task is handed over either way: a record that missed the
      // acknowledgement is only less informative, and is said on the span.
      if (ack.status !== 'none')
        try {
          await tasks.saveTask({ ...task, ack });
        } catch {
          span.set('agent.task.ack_unrecorded', true);
        }
      const acknowledged: Acknowledged =
        ack.status === 'posted'
          ? 'posted'
          : ack.status === 'failed'
            ? 'failed'
            : 'none';
      span.set('agent.task.ack', acknowledged);
      return { id: name, ack: acknowledged };
    }),
  inFlight: async () => statusText(await tasks.all(), clock.now()),
});

/**
 * Hands yourself a task to do in a run of its own, and returns its id at
 * once.
 *
 * Use it for anything longer than a lookup, and for anything on your
 * computer (the browser, a CAPTCHA, the desktop): a reply run or a call only
 * talks, and is ended after a few minutes. `task` must stand alone (what
 * was asked, by whom, the facts you found, what done looks like), because
 * the run that does it won't remember this one. `label` is a few words
 * naming it. With `channelId`, and `root` for a thread, the run reports back
 * there, and `ack` is required: the line saying you're on it, which is
 * posted there for you only once the task is saved. Don't post your own.
 * `ack` in the result says whether it got there.
 */
export const doLater = async (
  { work }: Pick<LaterContext, 'work'>,
  asked: {
    readonly task: string;
    readonly label: string;
    readonly channelId?: string;
    readonly root?: string;
    readonly ack?: string;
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

/** The tasks you have handed yourself: waiting, running, or just finished, with the latest update of each, as text. */
export const listLater = ({
  work,
}: Pick<LaterContext, 'work'>): Promise<string> => work.inFlight();

const report = (
  {
    tasks,
    post,
    clock,
    locks,
  }: Pick<LaterContext, 'tasks' | 'post' | 'clock' | 'locks'>,
  taskId: string,
  kind: Report['kind'],
  text: string,
  outcome?: 'done' | 'failed'
): Promise<{ readonly delivery: Delivery['status'] }> =>
  // One report at a time per task in this process: two finals can't both
  // pass the check below.
  forTask(locks, taskId, async () => {
    const line = text.trim();
    if (line === '') throw new Error('text: empty');
    const record = await tasks.read(taskId);
    if (record === undefined) throw new Error(`taskId: no task ${taskId}`);
    if (finalOf(record) !== undefined || record.run?.status === 'finished')
      throw new Error(`${taskId} is already finished`);
    const reported = {
      kind,
      text: line,
      ...(outcome === undefined ? {} : { outcome }),
    };
    if (!shouldPost(kind, line, record.reports, clock.now())) {
      await tasks.addReport(taskId, {
        ...reported,
        delivery: { status: 'coalesced' },
      });
      return { delivery: 'coalesced' };
    }
    // On record before it is posted: if the answer is never recorded, the
    // run's end knows it may have got through and says nothing over it.
    const pending = await tasks.addReport(taskId, {
      ...reported,
      delivery: { status: 'pending' },
    });
    const delivery = await deliver(post, record.task, line);
    await tasks.addReport(taskId, { ...reported, delivery }, pending);
    return { delivery: delivery.status };
  });

/**
 * Tells whoever is waiting on a task you're doing where it stands, in a
 * plain line: kind "blocker" for something you can't get past on your own
 * (it is always posted), or "milestone" for progress worth knowing (posted
 * at most every ten minutes; one sooner is kept and not posted).
 * `delivery` says whether it reached them.
 */
export const reportProgress = (
  context: Pick<LaterContext, 'tasks' | 'post' | 'clock' | 'locks'>,
  {
    taskId,
    kind,
    text,
  }: {
    readonly taskId: string;
    readonly kind: 'milestone' | 'blocker';
    readonly text: string;
  }
): Promise<{ readonly delivery: Delivery['status'] }> =>
  report(context, taskId, kind, text);

/**
 * Ends a task you're doing with your final word to whoever asked: the
 * result, or why it couldn't be done. Exactly once per task. `delivery`
 * says whether it reached them; if it is "failed", say so in your notes.
 */
export const finishTask = (
  context: Pick<LaterContext, 'tasks' | 'post' | 'clock' | 'locks'>,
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

export const laterModule = module({
  name: 'later',
  summary:
    'Hand yourself a task to do in a run of its own, so talking and working never share a run; report on it while you do it.',
  file: import.meta.path,
  functions: { doLater, listLater, reportProgress, finishTask },
});

export const laterCapabilities =
  behavior<LaterContext>().capability(laterModule);
