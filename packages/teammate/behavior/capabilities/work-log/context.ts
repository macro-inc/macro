/**
 * The work log's context: the agent's relay, its spans and log, and the wake
 * a script runs in. The only file of the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { harnessTimeoutMs } from '../../context/harness.ts';
import type { Base } from '../../context/index.ts';
import { type Digest, safeId } from '../jobs/digest.ts';
import { wakeVariable } from '../secrets/config.ts';
import type { WorkLogWire } from './wire.ts';

export type WorkLogPorts = WorkLogWire & {
  /** The wake a script's process runs in; none outside one. */
  readonly wakeId: () => string | undefined;
  /** A new row id. */
  readonly id: () => string;
};

/** The ports, for any area that writes rows (CAPTCHA, sign-in). */
export const workLogPorts = (
  base: Pick<Base, 'relay' | 'trace' | 'log'>
): WorkLogPorts => ({
  relay: base.relay,
  fetch: (request) => fetch(request),
  trace: base.trace,
  timeoutMs: harnessTimeoutMs,
  log: base.log,
  wakeId: () => {
    const given = process.env[wakeVariable];
    return given === undefined || given === '' ? undefined : given;
  },
  id: () => Bun.randomUUIDv7(),
});

/**
 * The Macro task a note's `taskId` stands for, and where it came from:
 * `given` as is, from a `job`'s Macro task, or none for a job without one
 * (`jobWithoutTask`).
 */
export type NoteTask =
  | { readonly source: 'given' | 'job'; readonly taskId: string }
  | { readonly source: 'jobWithoutTask' };

/** A note's ports: the wire's, and the Macro task a `taskId` stands for. */
export type WorkLogNotePorts = WorkLogPorts & {
  /**
   * The Macro task `taskId` names. A job's own task id (what a job's run is
   * told, and what `finishTask` takes) is no Macro task: it stands for the
   * job's Macro task, or none when the job has none. Any other id is taken
   * as given.
   */
  readonly macroTask: (taskId: string) => Promise<NoteTask>;
};

/** The agent's jobs, as `macroTask` reads them. */
type Jobs = {
  readonly read: (
    id: string
  ) => Promise<Pick<Digest, 'macroTaskId'> | undefined>;
};

/** The longest id read as a job's: a job id is a UUID; longer is a Macro id or noise. */
const jobIdMax = 64;

/** `macroTask` over the agent's jobs. */
export const macroTaskOf =
  (jobs: Jobs) =>
  async (taskId: string): Promise<NoteTask> => {
    const job =
      taskId.length <= jobIdMax && safeId(taskId)
        ? await jobs.read(taskId)
        : undefined;
    if (job === undefined) return { source: 'given', taskId };
    return job.macroTaskId === undefined
      ? { source: 'jobWithoutTask' }
      : { source: 'job', taskId: job.macroTaskId };
  };

export const workLogContext = (base: Base, jobs: Jobs) =>
  behavior<Base>().decorate({
    workLog: {
      ...workLogPorts(base),
      macroTask: macroTaskOf(jobs),
    } satisfies WorkLogNotePorts,
  });

export type WorkLogContext = ContextOf<ReturnType<typeof workLogContext>>;
