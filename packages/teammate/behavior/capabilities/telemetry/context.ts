import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { errorMessage } from '@macro-inc/muppet/core/error';
import { channel } from '@macro-inc/muppet/core/event';
import type { SpanReader } from '@macro-inc/muppet/utilities/telemetry';
import { agentLedger, dayAt } from '../../agent/budget.ts';
import type { Base } from '../../context/index.ts';
import { failuresLog } from '../../context/log.ts';
import { keyHeader } from '../../context/relay.ts';
import type { WatchedRing } from '../../context/telemetry.ts';
import { routeName, telemetryClient, telemetryHandler } from './bridge.ts';
import {
  type CapabilityFailed,
  failureOf,
  failuresAt,
  telemetryRecords,
} from './failures.ts';

/**
 * Hands on each failure the ring's spans record, as each span ends. The
 * watcher stays synchronous; a hand-off that fails goes to `lost`.
 */
export const watchFailures = (
  ring: Pick<WatchedRing, 'watch'>,
  push: (failed: CapabilityFailed) => Promise<void>,
  lost: (error: unknown) => void
): (() => void) =>
  ring.watch((span) => {
    const failed = failureOf(span);
    if (failed !== undefined) void push(failed).catch(lost);
  });

type Made = {
  readonly spans: SpanReader;
  readonly failures: ReturnType<typeof channel<CapabilityFailed>>;
};

/**
 * The spans the agent reads: in its own process, its ring, which it also
 * serves its scripts and watches for failures; in a script's process, that
 * ring over the relay, and no failures (they are seen where the ring is).
 */
const make = (base: Base): Made => {
  // Made by this process's own work as it runs: never replayed, and not to
  // be held behind a fence that waits for that work.
  const failures = channel<CapabilityFailed>('dependent');
  const side = base.side;
  if (side.kind === 'script')
    return {
      spans: telemetryClient({
        relay: base.relay,
        keyHeader,
        send: (request) => fetch(request),
      }),
      failures,
    };
  side.serve(routeName, telemetryHandler(base.ring));
  watchFailures(base.ring, failures.push, (error) =>
    base.log.event(failuresLog, {
      kind: 'telemetry',
      error: errorMessage(error),
    })
  );
  return { spans: base.ring, failures };
};

/** Made once per context: the agent's process serves and watches its ring once. */
const made = new WeakMap<Base, Made>();

/**
 * What telemetry adds to the agent's context: where it reads its spans, and
 * its failure records (`state/memory/telemetry`). Its source is each
 * failure, as its span ends.
 */
export const telemetryContext = (base: Base) => {
  const known = made.get(base) ?? make(base);
  made.set(base, known);
  // The ledger the budget keeps (`agent/budget.ts`), read for what today spent.
  const ledger = agentLedger(base);

  return behavior<Base>()
    .decorate({
      spans: known.spans,
      telemetryRecords: telemetryRecords({
        disk: base.disk,
        join: base.join,
        directory: failuresAt(base.state, base.join),
      }),
      budgetToday: async () => {
        const { timeZone, budget } = base.config;
        const day = dayAt(base.clock.now(), timeZone);
        return {
          spent: await ledger.spent(day),
          perDayUsd: budget.perDayUsd,
          began: day.toZonedDateTime({ timeZone }).toInstant(),
        };
      },
    })
    .source({ capabilityFailures: known.failures.source });
};

export type TelemetryContext = ContextOf<ReturnType<typeof telemetryContext>>;
