import type { Agent } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { errorMessage } from '@macro-inc/muppet/core/error';
import type { Source } from '@macro-inc/muppet/core/event';
import { mostLimit } from '@macro-inc/muppet/utilities/telemetry';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { longestWakeMs } from '../../agent/profile.ts';
import type { Trace } from '../../agent/trace.ts';
import type { Wakes } from '../../agent/wakes.ts';
import {
  type Decision,
  decide,
  diagnosisEvent,
  diagnosisRequest,
  endsWake,
  recovers,
} from '../../capabilities/telemetry/diagnosis.ts';
import {
  type CapabilityFailed,
  failedTraceparent,
  type Outcome,
  type TelemetryRecords,
} from '../../capabilities/telemetry/failures.ts';
import { failuresLog, type Log } from '../../context/log.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import type { WatchedRing } from '../../context/telemetry.ts';

/** Whether the decision wakes the agent, and the decision's span to start it under. */
type Woken =
  | { readonly wake: false }
  | { readonly wake: true; readonly under: string | undefined };

type Needs = {
  readonly ring: Pick<WatchedRing, 'recent' | 'watch'>;
  readonly telemetryRecords: TelemetryRecords;
  readonly wakes: Pick<Wakes, 'of'>;
  readonly clock: Pick<Clock, 'now' | 'sleep'>;
  readonly trace: Trace;
  readonly log: Pick<Log, 'event'>;
  /** What today's runs have cost, the day's cap, and when the owner's today began. */
  readonly budgetToday: () => Promise<{
    readonly spent: number;
    readonly perDayUsd: number;
    readonly began: Temporal.Instant;
  }>;
  readonly agent: Agent;
};

/**
 * Watches the failure's wake from now until it ends (or until no wake could
 * still be running): whether it ran a script that worked after the failure.
 * Watched as spans end, so a long wake's early recovery is seen even after
 * the ring has let it go; what the ring already holds is read first, for the
 * spans that ended before this started watching.
 */
const watchWake = (
  ring: Needs['ring'],
  clock: Needs['clock'],
  failed: CapabilityFailed,
  wakeId: string
): Promise<{ readonly recovered: boolean }> => {
  const before = ring.recent({ limit: mostLimit });
  let recovered = before.some((span) => recovers(span, failed));
  if (before.some((span) => endsWake(span, wakeId)))
    return Promise.resolve({ recovered });
  return new Promise((resolve) => {
    let done = false;
    const stop = ring.watch((span) => {
      if (recovers(span, failed)) recovered = true;
      if (endsWake(span, wakeId)) finish();
    });
    const finish = () => {
      if (done) return;
      done = true;
      stop();
      resolve({ recovered });
    };
    // However the wait ends, the watch is let go.
    void clock.sleep(longestWakeMs).then(finish, finish);
  });
};

/**
 * A failure the ring saw may wake the agent to diagnose it, once the wake it
 * happened in has ended, if that wake didn't recover, within the limits
 * (`telemetry/diagnosis.ts`). Never for a diagnosis's own failure. What came
 * of each is recorded beside it, dated when it was decided, and each
 * decision is an `agent.diagnosis` span.
 */
export const diagnosisHandlers = (telemetry: {
  readonly sources: { readonly capabilityFailures: Source<CapabilityFailed> };
}) => {
  /** The failures being diagnosed now: their wakes are diagnoses. */
  const diagnosing = new Set<CapabilityFailed>();
  /** Decisions one at a time, so two failures can't both pass a limit. */
  let deciding: Promise<unknown> = Promise.resolve();
  return behavior<Needs>()
    .source({ capabilityFailures: telemetry.sources.capabilityFailures })
    .on(
      (sources) => sources.capabilityFailures,
      async (failed, context) => {
        const { ring, telemetryRecords, wakes, clock, trace, log } = context;
        const record = (outcome: Outcome) =>
          telemetryRecords.decided(failed, outcome, clock.now());
        const { wakeId } = failed;
        if (
          wakeId !== undefined &&
          [...diagnosing].some((other) => wakes.of(other) === wakeId)
        )
          return record({ wake: 'skipped', why: 'diagnosis' });
        const watched =
          wakeId === undefined
            ? Promise.resolve({ recovered: false })
            : watchWake(ring, clock, failed, wakeId);
        // Detached, so the next failure isn't held up by this one's wake;
        // only the diagnosis wake itself is drained before a restart.
        void (async () => {
          const { recovered } = await watched;
          // Under the span that failed, so the failure, the decision and the
          // diagnosis wake read as one trace.
          const decided = deciding.then(() =>
            trace(
              'agent.diagnosis',
              async (span): Promise<Woken> => {
                span.set('agent.error_class', failed.errorClass);
                if (wakeId !== undefined)
                  span.set('agent.failed_wake_id', wakeId);
                const decision: Decision = recovered
                  ? { kind: 'skip', why: 'recovered' }
                  : await (async () => {
                      const budget = await context.budgetToday();
                      return decide({
                        failed,
                        lines: await telemetryRecords.lines(),
                        now: clock.now(),
                        dayBegan: budget.began,
                        spent: budget.spent,
                        perDayUsd: budget.perDayUsd,
                      });
                    })();
                span.set('agent.diagnosis.outcome', decision.kind);
                if (decision.kind === 'skip') {
                  span.set('agent.diagnosis.skip_reason', decision.why);
                  await record({ wake: 'skipped', why: decision.why });
                  return { wake: false };
                }
                await record({ wake: 'diagnosed' });
                return { wake: true, under: span.traceparent() };
              },
              failedTraceparent(failed)
            )
          );
          deciding = decided.catch(() => undefined);
          const woken = await decided;
          if (!woken.wake) return;
          diagnosing.add(failed);
          try {
            // The wake's span is a child of the decision's.
            await trackMaintenanceTask(() =>
              trace(
                'agent.diagnosis.wake',
                () => context.wake(diagnosisRequest(failed)),
                woken.under
              )
            );
          } finally {
            diagnosing.delete(failed);
          }
        })().catch((error: unknown) =>
          log.event(failuresLog, {
            kind: 'diagnosis',
            event: diagnosisEvent,
            error: errorMessage(error),
          })
        );
      }
    );
};
