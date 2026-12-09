/**
 * Each job someone asked for is a Macro task assigned to the teammate's own
 * user (never in an agent-assigned project, which would start a session per
 * task), so the work shows where people track work, and Activity and
 * billing hang off it. Internal runtime follow-ups (unanswered-reply rescues,
 * orphaned steering messages) are not tracked as Macro tasks. The task follows
 * the job: in progress while it waits or runs, completed or canceled when it
 * ends, with the final word as a comment. Pure mapping here; the port is the
 * later area's context.
 */
import type { TaskPriority, TaskStatus } from '@macro-inc/sdk';
import { match } from 'ts-pattern';
import { type Digest, finalOf, finished, type Priority } from './digest.ts';

/** What the job runner does to a job's Macro task. Never throws past the caller's log. */
export type JobTasks = {
  /** Creates the task, assigned to the teammate itself; resolves to its id. */
  readonly create: (name: string, markdown: string) => Promise<string>;
  readonly setStatus: (taskId: string, status: TaskStatus) => Promise<void>;
  readonly setPriority: (
    taskId: string,
    priority: TaskPriority
  ) => Promise<void>;
  /** The task's priority as Macro has it now, if it has one. */
  readonly priority: (taskId: string) => Promise<TaskPriority | undefined>;
  readonly comment: (taskId: string, text: string) => Promise<void>;
  /**
   * Starts the teammate's timer on the task, as a person's: the one timer it
   * may have, so one already running (on any task) is stopped and saved
   * first.
   */
  readonly startTimer: (taskId: string) => Promise<void>;
  /**
   * Stops and saves the teammate's running timer, when it is on `taskId`
   * (any task when undefined). One past Macro's 8-hour limit, whose end is
   * unknown, is thrown away instead.
   */
  readonly stopTimer: (taskId: string | undefined) => Promise<TimerStop>;
};

/** What stopping the timer came to. */
export type TimerStop = 'stopped' | 'none' | 'other' | 'discarded';

/** The task's status for a job's state. A blocked or paused job is still in progress: Macro has neither. */
export const taskStatusOf = (digest: Pick<Digest, 'status'>): TaskStatus =>
  match(digest.status)
    .with(
      'queued',
      'running',
      'blocked',
      'paused',
      () => 'in_progress' as const
    )
    .with('done', () => 'completed' as const)
    .with('failed', 'cancelled', () => 'canceled' as const)
    .exhaustive();

/** A job's priority as its task's: Macro's Medium is a job's normal. */
export const taskPriorityOf = (priority: Priority): TaskPriority =>
  priority === 'normal' ? 'medium' : priority;

/** A task's priority as its job's. */
export const jobPriorityOf = (priority: TaskPriority): Priority =>
  priority === 'medium' ? 'normal' : priority;

/** What has been done to a job's task: its status, its priority, and whether the final word is on it. */
export type Synced = {
  readonly status: TaskStatus;
  readonly priority?: TaskPriority;
  readonly commented: boolean;
};

/** What the task of a job still needs, given what was done to it already. */
export const taskWork = (
  digest: Digest,
  synced: Synced | undefined
): {
  readonly status?: TaskStatus;
  readonly priority?: TaskPriority;
  readonly comment?: string;
} => {
  const status = taskStatusOf(digest);
  const final = finalOf(digest);
  const comment =
    finished(digest) && synced?.commented !== true
      ? (final?.text ??
        `Ended ${digest.status}${digest.run?.outcome === undefined ? '' : ` (${digest.run.outcome})`} without a final word.`)
      : undefined;
  const priority = taskPriorityOf(digest.priority);
  return {
    ...(synced?.status === status ? {} : { status }),
    ...(finished(digest) || synced?.priority === priority ? {} : { priority }),
    ...(comment === undefined ? {} : { comment }),
  };
};
