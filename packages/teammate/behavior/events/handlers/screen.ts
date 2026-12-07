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
 * mail, jobs) keeps running, so taking control wakes nothing. Every
 * hand-back wakes the agent once, to say control is back: whether its steps
 * were refused during the drive, and whether it had asked for the take-over
 * (`screen.ask`, by the human-check solver's hand-off). It may have nothing
 * to do.
 */
export const screenHandlers = (sources: ReturnType<typeof screenSources>) =>
  behavior<{ readonly screen: ScreenPorts } & Pick<Base, 'log'>>()
    .use(sources)
    .on(
      (sources) => sources.computer,
      async (event, context) => {
        if (event.kind !== 'controlReturned') {
          await context.log.event(logStream, {
            event: event.kind,
            drive: event.driveId,
          });
          return;
        }
        const interrupted = await context.screen.interrupted(event.driveId);
        // A drive with no record of when it began is judged by its hand-back:
        // an ask in the two hours before it counts.
        const asked = await context.screen.askedBefore(
          event.takenAt ?? event.at
        );
        await context.log.event(logStream, {
          event: event.kind,
          drive: event.driveId,
          interrupted,
          asked,
        });
        if (asked) await context.screen.answered();
        // Not awaited: the source moves on, so a take-over during this wake is still seen.
        void context
          .wake(returnedWake(event, { refused: interrupted, asked }))
          .catch((error: unknown) =>
            context.log.event(logStream, {
              event: 'resume_failed',
              drive: event.driveId,
              error: String(error),
            })
          );
      }
    );
