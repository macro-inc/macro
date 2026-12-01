import type { EventContext } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Wakes } from '../../agent/wakes.ts';
import { jobOf } from '../../capabilities/later/index.ts';
import {
  jobsSection,
  orphanedWork,
  type SteerNeeds,
} from '../../capabilities/steer/index.ts';
import type { Base } from '../../context/index.ts';
import type { Work } from '../../contracts.ts';
import type { Section } from './prompt.ts';

const steerLog = 'steer';

/** Every wake knows which tasks are running now, so a message about one reaches it instead of a guess. A task's own run isn't shown itself. */
export const showJobs: Section<SteerNeeds> = async (
  { wake, add },
  { steer }
) => {
  const own = jobOf(wake.event)?.taskId;
  const text = jobsSection(
    (await steer.running.all()).filter(({ job }) => job?.taskId !== own)
  );
  if (text !== undefined) add(text);
};

type Needs = SteerNeeds &
  Pick<Base, 'trace'> & {
    readonly wakes: Pick<Wakes, 'of'>;
    readonly work: Pick<Work, 'start'>;
    readonly log: Pick<Base['log'], 'event'>;
  };

/**
 * A task's run that ended before reading messages passed on to it: a run of
 * its own answers them where the task reported back, so nobody who was told
 * "passed on" is left waiting. Notes about the computer are only dropped.
 */
export const answerOrphans = async (
  event: EventContext,
  { steer, wakes, work, log, trace }: Needs
): Promise<void> => {
  const job = jobOf(event);
  const wakeId = wakes.of(event.payload);
  if (job === undefined || wakeId === undefined) return;
  const orphans = (await steer.notes.orphans(wakeId)).filter(
    ({ kind }) => kind === 'message'
  );
  if (orphans.length === 0) return;
  await trace(
    'agent.note.orphaned',
    async (span) => {
      span.set('agent.task_id', job.taskId);
      span.set('agent.wake_id', wakeId);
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
      const { id } = await work.start({
        ...orphanedWork(job, orphans),
        channelId: job.channelId,
        ...(job.root === undefined ? {} : { root: job.root }),
      });
      span.set('agent.note.answered_by', id);
    },
    orphans[0]?.traceparent
  );
};

export const steerHandlers = () =>
  behavior<Needs>()
    .on(
      (sources) => sources.hooks.postReply,
      ({ wake }, context) => answerOrphans(wake.event, context)
    )
    .on(
      (sources) => sources.hooks.failed,
      (failure, context) =>
        failure.kind === 'wake'
          ? answerOrphans(failure.wake.event, context)
          : Promise.resolve()
    );
