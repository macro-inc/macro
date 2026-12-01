import { behavior } from '@macro-inc/muppet/core/behavior';
import { logStream } from '../../capabilities/screen/config.ts';
import type { ScreenPorts } from '../../capabilities/screen/context.ts';
import { returnedWake } from '../../capabilities/screen/wake.ts';
import type { Base } from '../../context/index.ts';
import type { screenSources } from '../sources/screen.ts';

/**
 * A take-over pauses only the agent's computer use: its desktop and browser
 * steps refuse while a person drives (`behavior/agent/computer.ts`,
 * `capabilities/browser/driver.ts`), and everything else (replies, calls,
 * mail, jobs) keeps running, so taking control wakes nothing. On hand-back
 * the agent is woken only if a step was refused during the drive and no
 * running job was told of it (`screen.resumedBy`), to look at the screen
 * again and carry on.
 */
export const screenHandlers = (sources: ReturnType<typeof screenSources>) =>
  behavior<{ readonly screen: ScreenPorts } & Pick<Base, 'log'>>()
    .use(sources)
    .on(
      (sources) => sources.computer,
      async (event, context) => {
        const interrupted =
          event.kind === 'controlReturned' &&
          (await context.screen.interrupted(event.driveId)) &&
          // A job told of the drive carries on by itself.
          !(await context.screen.resumesItself(event.driveId));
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
