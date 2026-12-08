/**
 * Pending brain migrations wake the agent. At boot (a runtime update is a
 * restart) and on a daily schedule, the check works out what is pending and
 * raises `migrationsAvailable` when something is due (`pending.ts`); that
 * event wakes the agent, which decides, asks its owner where it should, and
 * answers with `applyMigration` or `declineMigration`.
 */
import { behavior, type Wake } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import type { Fired, Schedules } from '@macro-inc/muppet/utilities/schedules';
import { ensureInternal } from '../../capabilities/heartbeat/schedules.ts';
import { settings } from '../../capabilities/migrations/config.ts';
import type { MigrationsContext } from '../../capabilities/migrations/index.ts';
import {
  type Available,
  check,
} from '../../capabilities/migrations/pending.ts';
import { availablePrompt } from '../../capabilities/migrations/prompt.ts';
import type { Base } from '../../context/index.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import { recordOutcome } from './outcome.ts';

const availableSpan = 'agent.migration.available';
const checkSpan = 'agent.migration.check';

type Needs = MigrationsContext &
  Pick<Base, 'log'> & {
    readonly schedules: Pick<Schedules, 'set' | 'list' | 'pause'>;
  };

/** Makes sure the daily check exists, leaving it alone if it does. */
export const ensureCheck = async (
  schedules: Pick<Schedules, 'set' | 'list' | 'pause'>
): Promise<void> => {
  await ensureInternal(schedules, settings.schedule, {
    every: settings.every,
    why: 'Looks for brain migrations the runtime carries that you have not answered.',
  });
};

/** Checks, in a span, logging (never throwing) when it can't; first tells the owner what is still to be told. */
const checked = async (context: Needs): Promise<void> => {
  await context.migrations.tell.flush();
  try {
    await context.trace(checkSpan, async (span) => {
      const raised = await check(context);
      span.set('agent.migration.raised', raised?.pending.length ?? 0);
    });
  } catch (error) {
    await context.log.event(settings.log, { check: String(error) });
  }
};

/** Wakes the agent for what was raised, in a span, logging (never throwing) when the wake can't start. */
const wakeFor = async (
  raised: Available,
  context: Needs & { readonly wake: Wake }
): Promise<void> => {
  try {
    await context.trace(availableSpan, async (span) => {
      span.set('agent.migration.pending', raised.pending.length);
      span.set(
        'agent.migration.numbers',
        raised.pending.map(({ number }) => number).join(',')
      );
      span.set(
        'agent.migration.ask_owner_now',
        raised.pending.filter(({ askOwnerNow }) => askOwnerNow).length
      );
      // What the agent answers on its own in this wake goes to its owner
      // as one DM when the wake ends.
      const woke = await context.migrations.tell.during(() =>
        context.wake(availablePrompt(raised))
      );
      recordOutcome(span, 'agent.migration', woke);
    });
  } catch (error) {
    await context.log.event(settings.log, { wake: String(error) });
  }
};

export const migrationsHandlers = (
  clock: { readonly sources: { readonly schedules: Source<Fired> } },
  boot: { readonly sources: { readonly started: Source<Started> } },
  available: Source<Available>
) =>
  behavior<Needs>()
    .source({
      schedules: clock.sources.schedules,
      started: boot.sources.started,
      migrationsAvailable: available,
    })
    .on(
      (sources) => sources.started,
      async (_started, context) => {
        try {
          await ensureCheck(context.schedules);
        } catch (error) {
          await context.log.event(settings.log, { schedule: String(error) });
        }
        await checked(context);
      }
    )
    .on(
      (sources) => sources.schedules,
      async (fired, context) => {
        if (fired.name === settings.schedule) await checked(context);
      }
    )
    .on(
      (sources) => sources.migrationsAvailable,
      async (raised, context) => {
        // The event doesn't wait on the agent's work. A wake that fails
        // leaves the migrations pending, for the next check.
        void trackMaintenanceTask(() => wakeFor(raised, context));
      }
    );
