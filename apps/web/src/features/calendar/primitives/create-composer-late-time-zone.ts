import { until } from '@solid-primitives/promise';
import { ResultAsync } from 'neverthrow';
import type { Accessor } from 'solid-js';

/**
 * A new event's composer that opened before the person's zone was known
 * starts in the device's. Once the zone is known it seeds the draft, unless
 * the person changed it first or closed it.
 */
export function createComposerLateTimeZone(input: {
  known: Accessor<boolean>;
  isDirty: () => boolean;
  apply: () => void;
}) {
  const applyWhenKnown = async () => {
    if (input.known()) return;
    // Closing the composer first rejects the wait.
    const arrived = await ResultAsync.fromPromise(
      until(input.known),
      () => 'closed' as const
    );
    if (arrived.isErr() || input.isDirty()) return;
    input.apply();
  };
  return { completion: applyWhenKnown() };
}
