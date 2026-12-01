/**
 * A migration Macro asked for wakes the agent, once per request: it decides,
 * usually with its owner, and answers with `applyMigration` or
 * `declineMigration`.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import { requestedPrompt } from '../../capabilities/migrations/prompt.ts';
import type { Base } from '../../context/index.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import type { Requested } from '../sources/migrations.ts';
import { recordOutcome } from './outcome.ts';

const requestedSpan = 'agent.migration.requested';

export const migrationsHandlers = (requested: Source<Requested>) =>
  behavior<Pick<Base, 'trace'>>()
    .source({ migrationRequested: requested })
    .on(
      (sources) => sources.migrationRequested,
      async (migration, context) => {
        // The source doesn't wait on the agent's work: another request can
        // come in meanwhile. A wake that fails leaves the request standing,
        // for the next boot or reminder.
        void trackMaintenanceTask(() =>
          context
            .trace(requestedSpan, async (span) => {
              span.set('agent.migration.number', migration.number);
              span.set('agent.migration.ask_owner', migration.askOwner);
              const woke = await context.wake(requestedPrompt(migration));
              recordOutcome(span, 'agent.migration', woke);
              return woke;
            })
            .catch(() => undefined)
        );
      }
    );
