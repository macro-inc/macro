import { behavior } from '@macro-inc/muppet/core/behavior';
import { logStream } from '../../capabilities/screen/config.ts';
import type { ScreenPorts } from '../../capabilities/screen/context.ts';
import { returnedWake } from '../../capabilities/screen/wake.ts';
import type { RunningWakes } from '../../capabilities/steer/running.ts';
import type { Base } from '../../context/index.ts';
import type { screenSources } from '../sources/screen.ts';

/**
 * A take-over pauses only the agent's computer use: its desktop and browser
 * steps refuse while a person drives (`behavior/agent/computer.ts`,
 * `capabilities/browser/driver.ts`), and everything else (replies, calls,
 * mail, jobs) keeps running, so taking control wakes nothing. On hand-back
 * the agent is woken only if a step was refused during the drive and no
 * running job was told of it and still runs (`screen.resumedBy`), to look at the screen
 * again and carry on.
 */
type Needs = {
  readonly screen: ScreenPorts;
  /** Which jobs run now (`steer`): a job told of a drive that ended since hears nothing more. */
  readonly steer: { readonly running: Pick<RunningWakes, 'job'> };
} & Pick<Base, 'log'>;

/** Whether the job told of `driveId` still runs, so it carries on from the hand-back by itself. */
const carriesOn = async (
  driveId: string,
  { screen, steer }: Pick<Needs, 'screen' | 'steer'>
): Promise<boolean> => {
  const taskId = await screen.resumer(driveId);
  return (
    taskId !== undefined && (await steer.running.job(taskId)) !== undefined
  );
};

export const screenHandlers = (sources: ReturnType<typeof screenSources>) =>
  behavior<Needs>()
    .use(sources)
    .on(
      (sources) => sources.computer,
      async (event, context) => {
        const interrupted =
          event.kind === 'controlReturned' &&
          (await context.screen.interrupted(event.driveId)) &&
          // A job told of the drive, still running now, carries on by itself.
          !(await carriesOn(event.driveId, context));
        await context.log.event(logStream, {
          event: event.kind,
          drive: event.driveId,
          ...(event.kind === 'controlReturned' ? { interrupted } : {}),
        });
        if (event.kind !== 'controlReturned' || !interrupted) return;
        // Not awaited: the source moves on, so a take-over during this wake is still seen.
        void context.wake(returnedWake(event)).catch((error: unknown) =>
          context.log.event(logStream, {
            event: 'resume_failed',
            drive: event.driveId,
            error: String(error),
          })
        );
      }
    );
