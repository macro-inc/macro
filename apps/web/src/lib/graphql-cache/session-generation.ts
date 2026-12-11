import { perfMark } from '@app/observability/perf-marks';
import { clearCachedResults } from '@core/util/cache';
import { Telemetry } from '@macro-inc/observability';
import { createSignal } from 'solid-js';
import {
  startupAuthorityHint,
  UNKNOWN_CACHE_GENERATION,
} from './generation-mirror';

/** One owner-issued response generation shared by every query and cache writer. */
export function createSessionGeneration(
  initialGeneration = UNKNOWN_CACHE_GENERATION
) {
  let current = {
    epoch: initialGeneration,
    paused: false,
  };
  // Baseline correction changes the shared-write stamp, not the rendered
  // session. Only a real transition notifies reactive consumers.
  const [version, notify] = createSignal(0);
  const state = () => {
    version();
    return current;
  };
  const setState = (next: typeof current) => {
    current = next;
    notify((value) => value + 1);
  };
  let transitions = Promise.resolve();
  let latestTransition: object | undefined;
  // What the latest transition settles on: its generation, or one adopted
  // while it ran.
  let settlesOn = initialGeneration;
  let initialized = false;
  let transitioned = false;
  // Earlier generations of the same session, still current.
  const adopted = new Set<string>();
  const listeners = new Set<() => void>();
  const baselines = new Set<() => void>();
  const isCurrent = (captured: unknown) =>
    !state().paused &&
    (captured === current.epoch ||
      adopted.has(captured as string) ||
      (!transitioned && captured === initialGeneration));

  return {
    state,
    /** Confirm a startup hint without delaying requests or first render. */
    initialize(generation: string) {
      if (initialized) {
        if (state().epoch !== generation)
          throw new Error('Cache session generation was already initialized');
        return;
      }
      initialized = true;
      const mirrorMatches = state().epoch === generation;
      perfMark('cache.generation-baseline', { mirrorMatches });
      const span = Telemetry.span('graphql.cache_generation_baseline');
      span.setAttr('cache.mirror_matches', mirrorMatches);
      span.end();
      if (!mirrorMatches) {
        current = { epoch: generation, paused: false };
        for (const listener of baselines) listener();
      }
    },
    /**
     * A new owner generation for the same account. Nothing about the session
     * changed, so nothing is retired or read again: responses stamped with the
     * one before stay current, and later writes carry this one.
     */
    adopt(generation: string) {
      if (!initialized) {
        initialized = true;
        current = { epoch: generation, paused: false };
      } else if (generation !== current.epoch) {
        adopted.add(current.epoch);
        current = { ...current, epoch: generation };
      } else return;
      settlesOn = generation;
      for (const listener of baselines) listener();
    },
    /** Restart a stale socket once so future frames carry the owner stamp. */
    onBaseline(listener: () => void) {
      baselines.add(listener);
      return () => {
        baselines.delete(listener);
      };
    },
    onChanged(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    // Dispatch snapshots must not subscribe their caller to later transitions.
    capture: () => current.epoch,
    isCurrent,
    /** Whether this page knows the owner's generation: a startup hint is not
     * confirmed until the owner's baseline (`initialize`) or a transition,
     * and the owner drops a write stamped with a hint the baseline corrects. */
    confirmed: () => initialized,
    /** Existing local cleanup only; never waits for a network permission proof. */
    async settled() {
      let pending: Promise<void>;
      do {
        pending = transitions;
        await pending;
      } while (pending !== transitions);
    },
    transition(
      retire: () => Promise<void>,
      generation: string = crypto.randomUUID()
    ): Promise<void> {
      initialized = true;
      transitioned = true;
      adopted.clear();
      settlesOn = generation;
      const attempt = {};
      latestTransition = attempt;
      clearCachedResults();
      setState({ epoch: generation, paused: true });
      for (const listener of listeners) listener();
      const transition = transitions.then(async () => {
        try {
          await retire();
        } finally {
          // Failed disk pruning stays quarantined in persistence. The durable
          // owner marker and new generation still fence old data; live reads
          // must remain usable even when this browser cannot write IndexedDB.
          if (latestTransition === attempt) {
            setState({ epoch: settlesOn, paused: false });
            for (const listener of listeners) listener();
          }
        }
      });
      // Keep the queue usable while the caller receives its cleanup failure.
      transitions = transition.catch(() => {});
      return transition;
    },
  };
}

export const cacheSessionGeneration = createSessionGeneration(
  startupAuthorityHint?.generation ?? UNKNOWN_CACHE_GENERATION
);
