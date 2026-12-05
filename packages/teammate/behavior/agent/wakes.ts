import { AsyncLocalStorage } from 'node:async_hooks';
import type { EventContext } from '@macro-inc/muppet/core/agent';

const activeWake = new AsyncLocalStorage<string | undefined>();

/** Carries a wake's id through its in-process work, including side calls. */
export const inWake = <Value>(
  id: string | undefined,
  run: () => Value
): Value => activeWake.run(id, run);

export const currentWake = (): string | undefined => activeWake.getStore();

/**
 * Which wake ran for an event. A wake's scripts run in processes of their
 * own and leave what they sent as receipts filed under the wake's id; the
 * handler that asked for the wake only holds the event's payload. This joins
 * the two, so a handler can tell what its own wake sent from what another
 * wake, running at the same time, sent in the same conversation.
 */
export type Wakes = {
  /** Called by the agent as each wake starts, before it runs anything. */
  readonly started: (event: EventContext, id: string) => void;
  /** The id of the latest wake for this payload, or undefined if none started. */
  readonly of: (payload: unknown) => string | undefined;
};

/** Wakes by payload, held weakly: an event that is gone is forgotten with it. */
export const wakes = (): Wakes => {
  const ids = new WeakMap<object, string>();
  return {
    started: ({ payload }, id) => {
      if (typeof payload === 'object' && payload !== null) ids.set(payload, id);
    },
    of: (payload) =>
      typeof payload === 'object' && payload !== null
        ? ids.get(payload)
        : undefined,
  };
};
