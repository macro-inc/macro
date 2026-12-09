import { clearDevtoolsEvents, registerDevtoolsSource } from '@app/lib/devtools';
import {
  type SamplingClass,
  samplingRates,
  telemetryEnvironment,
} from '@app/observability/sampling';
import { Telemetry } from '@macro-inc/observability';
import { TRACES_SOURCE, type TracesSnapshot } from '../core/traces';

function snapshot(): TracesSnapshot {
  const rates = samplingRates(telemetryEnvironment());
  return {
    // `always` is kept for every user, so it is dropped only with export off.
    exportOn: Telemetry.config.sampled('always'),
    sampling: Object.fromEntries(
      // `Object.keys` forgets that the keys are the sampling classes.
      (Object.keys(rates) as SamplingClass[]).map((samplingClass) => [
        samplingClass,
        {
          rate: rates[samplingClass],
          kept: Telemetry.config.sampled(samplingClass),
        },
      ])
    ),
  };
}

/**
 * The `traces` source. Its `span` events come from the tracing provider's
 * `onSpanEnd` hook, set in `observability/browser.ts`.
 */
export default function install(): () => void {
  return registerDevtoolsSource({
    id: TRACES_SOURCE,
    title: 'Traces',
    bufferSize: 2000,
    snapshot,
    actions: {
      clear: () => {
        clearDevtoolsEvents(TRACES_SOURCE);
        return null;
      },
    },
  });
}
