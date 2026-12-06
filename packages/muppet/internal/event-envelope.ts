import type { EventContext } from '../core/agent.ts';

/** What a source knows of an event beyond its payload. */
export type Envelope = Pick<EventContext, 'id' | 'traceparent' | 'occurredAt'>;

const envelopes = new WeakMap<object, Envelope>();

/** Records what the source knows of `payload`, for the runtime's `EventContext`. */
export const describeEvent = (payload: object, envelope: Envelope): void => {
  envelopes.set(payload, envelope);
};

/** What the payload's source recorded of it; nothing for a payload it didn't describe. */
export const envelopeOf = (payload: unknown): Envelope =>
  typeof payload === 'object' && payload !== null
    ? (envelopes.get(payload) ?? {})
    : {};
