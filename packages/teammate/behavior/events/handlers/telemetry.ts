import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { TelemetryContext } from '../../capabilities/telemetry/context.ts';
import type { CapabilityFailed } from '../../capabilities/telemetry/failures.ts';

/**
 * Every failure the ring sees is recorded, once, as its span ends: what
 * failed, its class and our words for it, with its trace. Nothing wakes the
 * agent for it here.
 */
export const telemetryHandlers = (telemetry: {
  readonly sources: { readonly capabilityFailures: Source<CapabilityFailed> };
}) =>
  behavior<Pick<TelemetryContext, 'telemetryRecords'>>()
    .source({ capabilityFailures: telemetry.sources.capabilityFailures })
    .on(
      (sources) => sources.capabilityFailures,
      (failed, { telemetryRecords }) => telemetryRecords.failure(failed)
    );
