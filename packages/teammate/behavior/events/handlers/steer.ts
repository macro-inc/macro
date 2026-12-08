import { spans } from '../../capabilities/steer/config.ts';
import {
  jobsSection,
  orphanedWork,
  type SteerNeeds,
} from '../../capabilities/steer/index.ts';
import type { Notes } from '../../capabilities/steer/notes.ts';
import type { Job } from '../../capabilities/steer/running.ts';
import type { Base } from '../../context/index.ts';
import type { Work } from '../../contracts.ts';
import type { Section } from './prompt.ts';

const steerLog = 'steer';

/** Every wake knows which tasks are running now, so a message about one reaches it instead of a guess. */
export const showJobs: Section<SteerNeeds> = async ({ add }, { steer }) => {
  const text = jobsSection(await steer.running.all());
  if (text !== undefined) add(text);
};

/** What answering a finished job's leftover messages needs. */
export type Orphans = Pick<Base, 'trace'> & {
  readonly steer: {
    readonly notes: Pick<Notes, 'orphan' | 'orphans' | 'restoreOrphans'>;
  };
  readonly work: Pick<Work, 'start'>;
  readonly log: Pick<Base['log'], 'event'>;
};

/**
 * A job that finished before reading messages passed on to it: an internal
 * run of its own answers them where the job reported back (without creating a
 * Macro task), so nobody who was told "passed on" is left waiting. Notes about
 * the computer are only dropped. A job that stopped on a blocker keeps its
 * notes for its next run.
 */
export const answerOrphans = async (
  job: Job,
  { steer, work, log, trace }: Orphans
): Promise<void> => {
  // Also any set aside before and put back when they couldn't be answered.
  await steer.notes.orphan(job.taskId);
  const orphans = (await steer.notes.orphans(job.taskId)).filter(
    ({ kind }) => kind === 'message'
  );
  if (orphans.length === 0) return;
  await trace(
    spans.orphaned,
    async (span) => {
      span.set('agent.task_id', job.taskId);
      span.set('agent.note.count', orphans.length);
      span.set('agent.note.reports_back', job.channelId !== undefined);
      if (job.channelId === undefined) {
        await log.event(steerLog, {
          task: job.taskId,
          orphaned: orphans.length,
          nowhere_to_answer: true,
        });
        return;
      }
      try {
        const { id } = await work.start({
          ...orphanedWork(job, orphans),
          channelId: job.channelId,
          ...(job.root === undefined ? {} : { root: job.root }),
          internal: true,
        });
        span.set('agent.note.answered_by', id);
      } catch (error) {
        // Not saved: the notes go back, for the listener's check or the next try.
        await steer.notes.restoreOrphans(job.taskId, orphans);
        throw error;
      }
    },
    orphans[0]?.traceparent
  );
};
