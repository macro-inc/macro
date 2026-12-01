/**
 * Each job someone asked for is a Macro task assigned to the teammate's own
 * user (never in an agent-assigned project, which would start a session per
 * task), so the work shows where people track work, and Activity and
 * billing hang off it. The task follows the job: in progress while it waits
 * or runs, completed or canceled when it ends, with the final word as a
 * comment. Pure mapping here; the port is the later area's context.
 */
import type { TaskStatus } from '@macro-inc/sdk';
import { match } from 'ts-pattern';
import { type Digest, finalOf, finished } from './digest.ts';

/** What the job runner does to a job's Macro task. Never throws past the caller's log. */
export type JobTasks = {
  /** Creates the task, assigned to the teammate itself; resolves to its id. */
  readonly create: (name: string, markdown: string) => Promise<string>;
  readonly setStatus: (taskId: string, status: TaskStatus) => Promise<void>;
  readonly comment: (taskId: string, text: string) => Promise<void>;
};

/** The task's status for a job's state. A blocked job is still in progress: Macro has no Blocked. */
export const taskStatusOf = (digest: Pick<Digest, 'status'>): TaskStatus =>
  match(digest.status)
    .with('queued', 'running', 'blocked', () => 'in_progress' as const)
    .with('done', () => 'completed' as const)
    .with('failed', 'cancelled', () => 'canceled' as const)
    .exhaustive();

/** What has been done to a job's task: its status, and whether the final word is on it. */
export type Synced = {
  readonly status: TaskStatus;
  readonly commented: boolean;
};

/** What the task of a job still needs, given what was done to it already. */
export const taskWork = (
  digest: Digest,
  synced: Synced | undefined
): { readonly status?: TaskStatus; readonly comment?: string } => {
  const status = taskStatusOf(digest);
  const final = finalOf(digest);
  const comment =
    finished(digest) && synced?.commented !== true
      ? (final?.text ??
        `Ended ${digest.status}${digest.run?.outcome === undefined ? '' : ` (${digest.run.outcome})`} without a final word.`)
      : undefined;
  return {
    ...(synced?.status === status ? {} : { status }),
    ...(comment === undefined ? {} : { comment }),
  };
};
