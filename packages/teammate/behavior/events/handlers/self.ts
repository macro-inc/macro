import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired } from '@macro-inc/muppet/utilities/schedules';
import { revertsSchedule } from '../../capabilities/heartbeat/schedules.ts';
import { actOnReverts, type Needs } from '../../capabilities/self/index.ts';

/** The stream the self area reports to. */
const logStream = 'self';

/**
 * The self-reverts schedule fired: act on the owner's revert requests from
 * the Activity tab. A failure is logged and tried again on the next firing.
 */
export const selfHandlers = (clock: {
  readonly sources: { readonly schedules: Source<Fired> };
}) =>
  behavior<Needs>()
    .source({ schedules: clock.sources.schedules })
    .on(
      (sources) => sources.schedules,
      async (fired, context) => {
        if (fired.name !== revertsSchedule) return;
        const acted = await actOnReverts(context).catch(
          async (error: unknown) => {
            await context.log.event(logStream, {
              op: 'reverts',
              outcome: 'failed',
              error:
                error instanceof Error
                  ? error.message.slice(0, 300)
                  : 'unknown',
            });
            return 'failed';
          }
        );
        if (acted !== 'none')
          await context.log.event(logStream, { op: 'reverts', outcome: acted });
      }
    );
