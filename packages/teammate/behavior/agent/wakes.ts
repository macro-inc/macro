import { AsyncLocalStorage } from 'node:async_hooks';
import type { EventContext } from '@macro-inc/muppet/core/agent';
import type { ModelRole } from './roles.ts';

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
  /**
   * The job a wake runs, with its role, its runs so far and whether it was
   * handed over as a computer job; undefined for a wake that runs no job
   * (a reply, a call).
   */
  readonly lane: (wakeId: string) => Lane | undefined;
};

/**
 * A job's wake: which job, whether it was handed over as a computer job,
 * the model role it asked for (the runtime picks the model, and may go
 * deeper on a later attempt), and which run of the job this is.
 */
export type Lane = {
  readonly jobId: string;
  readonly computer: boolean;
  readonly role?: ModelRole;
  readonly attempt: number;
  /** How many of the job's runs before this one failed without a final word: 0, 1 or 2. */
  readonly failedRuns: number;
};

/**
 * The lane of the wake being started now. The job runner wakes the agent
 * inside `inLane`; the wake that starts in that call records it.
 */
const current = new AsyncLocalStorage<Lane>();

/** Runs `wake` so that the wake it starts is the job's, in its lane. */
export const inLane = <Value>(lane: Lane, wake: () => Promise<Value>) =>
  current.run(lane, wake);

/** How many wakes' lanes are kept: far more than run at once. */
const lanesKept = 200;

/** Wakes by payload, held weakly: an event that is gone is forgotten with it. */
export const wakes = (): Wakes => {
  const ids = new WeakMap<object, string>();
  const lanes = new Map<string, Lane>();
  return {
    started: ({ payload }, id) => {
      if (typeof payload === 'object' && payload !== null) ids.set(payload, id);
      const lane = current.getStore();
      if (lane === undefined) return;
      lanes.set(id, lane);
      // The oldest go first: a wake long over needs no lane.
      for (const old of lanes.keys()) {
        if (lanes.size <= lanesKept) break;
        lanes.delete(old);
      }
    },
    lane: (wakeId) => lanes.get(wakeId),
    of: (payload) =>
      typeof payload === 'object' && payload !== null
        ? ids.get(payload)
        : undefined,
  };
};
