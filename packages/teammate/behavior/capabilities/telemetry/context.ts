import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { SpanReader } from '@macro-inc/muppet/utilities/telemetry';
import type { Base } from '../../context/index.ts';
import { keyHeader } from '../../context/relay.ts';
import { routeName, telemetryClient, telemetryHandler } from './bridge.ts';

/**
 * The spans the agent reads: in its own process, its ring, which it also
 * serves its scripts; in a script's process, that ring over the relay.
 */
const spansOf = (base: Base): SpanReader => {
  if (base.serve === undefined)
    return telemetryClient({
      relay: base.relay,
      keyHeader,
      send: (request) => fetch(request),
    });
  base.serve(routeName, telemetryHandler(base.ring));
  return base.ring;
};

/** One reader per context: the agent's process serves its ring once. */
const made = new WeakMap<Base, SpanReader>();

/** What telemetry adds to the agent's context: where it reads its spans. */
export const telemetryContext = (base: Base) => {
  const known = made.get(base);
  const spans = known ?? spansOf(base);
  if (known === undefined) made.set(base, spans);
  return behavior<Base>().decorate({ spans });
};

export type TelemetryContext = ContextOf<ReturnType<typeof telemetryContext>>;
