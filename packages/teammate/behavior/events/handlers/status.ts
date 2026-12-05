/**
 * The status line starts with the agent: on each boot its publisher starts
 * and says the agent is idle (or what is next), so a line a crash left
 * saying it was working doesn't stand. Only the running agent boots: a
 * script's process never publishes.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import type { StatusContext } from '../../capabilities/status/context.ts';

export const statusHandlers = (boot: {
  readonly sources: { readonly started: Source<Started> };
}) =>
  behavior<StatusContext>()
    .source({ started: boot.sources.started })
    .on(
      (sources) => sources.started,
      async (_started, { status }) => {
        status.publish();
      }
    );
