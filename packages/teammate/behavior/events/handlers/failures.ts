import { behavior } from '@macro-inc/muppet/core/behavior';
import { match } from 'ts-pattern';
import { budgetRefused } from '../../agent/budget.ts';
import { wakeCancelled, wakeTimedOut } from '../../agent/wake.ts';
import {
  failuresAt,
  runFailure,
  telemetryRecords,
} from '../../capabilities/telemetry/failures.ts';
import type { Base } from '../../context/index.ts';
import { failuresLog } from '../../context/log.ts';

/**
 * Nothing fails silently: a handler that threw and a wake that failed each
 * leave a line in the failures log, with the event they were about and the
 * error, and a record beside the agent's other failures
 * (`state/memory/telemetry/failures/`), with the event and the class
 * only. A handler that throws on every event otherwise looks exactly like a
 * quiet day. This is the handler on `hooks.failed` that lets the agent run
 * at all.
 */
export const failureHandlers = ({ version }: { readonly version: string }) =>
  behavior<Base>().on(
    (sources) => sources.hooks.failed,
    async (failure, { log, disk, join, state, clock }) => {
      const event = match(failure)
        .with({ kind: 'handler' }, ({ event }) => event.name)
        .with({ kind: 'wake' }, ({ wake }) => wake.event.name)
        .exhaustive();
      await log.event(failuresLog, {
        kind: failure.kind,
        event,
        error: failure.error,
      });
      // A wake the budget refused never ran, and one called off (a job
      // cancelled) was stopped on purpose: neither is a failure of anything.
      if (
        failure.kind === 'wake' &&
        (budgetRefused(failure.error) || wakeCancelled(failure.error))
      )
        return;
      await telemetryRecords({
        disk,
        join,
        directory: failuresAt(state, join),
      }).failure(
        runFailure({
          kind: failure.kind,
          event,
          version,
          timedOut: failure.kind === 'wake' && wakeTimedOut(failure.error),
          at: clock.now(),
        })
      );
    }
  );
