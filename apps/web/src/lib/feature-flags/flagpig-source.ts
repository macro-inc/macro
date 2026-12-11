import {
  makePersistedState,
  type PersistenceStorage,
} from '@app/lib/persistence';
import { fireAndForget } from '@core/util/fireAndForget';
import { ResultAsync } from 'neverthrow';
import { createSignal, startTransition } from 'solid-js';
import { z } from 'zod';
import type { FlagKey } from './declared';
import type { FeatureFlagSource } from './source';

/** How often the app asks flagPig again while open, besides on focus. */
export const FLAGPIG_REFRESH_MS = 3_000;

/** How long one ask may take before it counts as no answer. */
const FLAGPIG_TIMEOUT_MS = 5_000;

const FLAGS_RESPONSE = z.object({
  flags: z.record(z.string(), z.boolean()),
});

type FlagPigAnswer = z.infer<typeof FLAGS_RESPONSE>;

/** Where the last answer is kept, so a reload starts from it. */
export const FLAGPIG_STORAGE_KEY = 'macro:flagpig-flags';

/** The last answer in localStorage; unavailable storage only loses the head start. */
function localFlagStorage(): PersistenceStorage<FlagPigAnswer | undefined> {
  return {
    restore: () => {
      try {
        const stored = localStorage.getItem(FLAGPIG_STORAGE_KEY);
        const parsed = FLAGS_RESPONSE.safeParse(
          stored === null ? undefined : JSON.parse(stored)
        );
        return parsed.success ? parsed.data : undefined;
      } catch {
        return undefined;
      }
    },
    write: (answer) => {
      try {
        if (answer)
          localStorage.setItem(FLAGPIG_STORAGE_KEY, JSON.stringify(answer));
      } catch {
        // The next load waits for flagPig instead.
      }
    },
  };
}

type FlagPigOptions = {
  /** flagPig's origin and prefix, e.g. `SERVER_HOSTS.flagpig`. */
  host: string;
  fetch?: (url: string, init: RequestInit) => Promise<Response>;
  /** Calls `refresh` whenever flags should be asked again. */
  watch?: (refresh: () => void) => void;
  storage?: PersistenceStorage<FlagPigAnswer | undefined>;
};

/** Asks again on window focus and every `FLAGPIG_REFRESH_MS`. */
function watchWindow(refresh: () => void): void {
  window.addEventListener('focus', refresh);
  window.setInterval(refresh, FLAGPIG_REFRESH_MS);
}

/**
 * Flags from the local stack's flagPig (`tooling/flagpig`). It asks
 * `GET /api/flags` at once, on window focus and every few seconds, so a flip
 * in flagPig's dashboard shows without a reload. flagPig lists every flag
 * declared in `feature-flags.json`; a key it doesn't list reads off. An
 * unreachable (or hung: each ask times out) flagPig keeps the last answer;
 * with none yet, every flag reads off.
 *
 * Like PostHog's cached flags, it starts from the last answer it saw, so
 * code that decides once at boot (the browser cache) sees the flags of the
 * previous load rather than none.
 *
 * Plain `fetch`, not `safeFetch`: this polls a local tool, and a span per
 * poll would bury the stack's real traces.
 */
export function createFlagPigFlagSource(
  options: FlagPigOptions
): FeatureFlagSource {
  const fetchFn =
    options.fetch ?? ((url: string, init: RequestInit) => fetch(url, init));
  const [answer, setAnswer, restored] = makePersistedState(
    createSignal<FlagPigAnswer>(),
    { storages: options.storage ?? localFlagStorage() }
  );
  const [loaded, setLoaded] = createSignal(restored !== undefined);
  const [unreachable, setUnreachable] = createSignal(false);
  const listeners = new Set<() => void>();
  let inFlight: Promise<void> | undefined;

  // flagPig's JSON body, or undefined when there is no answer in time.
  const getJson = async (path: string): Promise<unknown> => {
    const response = await ResultAsync.fromPromise(
      fetchFn(`${options.host}${path}`, {
        signal: AbortSignal.timeout(FLAGPIG_TIMEOUT_MS),
      }),
      () => undefined
    );
    if (response.isErr()) return undefined;
    const body = await ResultAsync.fromPromise(
      response.value.json(),
      () => undefined
    );
    return body.unwrapOr(undefined);
  };

  const fetchAnswer = async (): Promise<FlagPigAnswer | undefined> => {
    const parsed = FLAGS_RESPONSE.safeParse(await getJson('/api/flags'));
    return parsed.success ? parsed.data : undefined;
  };

  // One request at a time: a focus during a poll joins the poll.
  const refresh = (): Promise<void> => {
    inFlight ??= (async () => {
      try {
        const next = await fetchAnswer();
        // A flip swaps flagged subtrees, often to lazy views: a transition
        // keeps the painted UI until the new one is ready.
        await startTransition(() => {
          // An unreachable flagPig keeps its last answer, so flags read off
          // only until a first answer. An unchanged answer sets nothing, so
          // no flag read re-runs.
          if (next && JSON.stringify(next) !== JSON.stringify(answer())) {
            setAnswer(next);
          }
          setUnreachable(next === undefined);
          setLoaded(true);
        });
      } finally {
        inFlight = undefined;
      }
      for (const listener of listeners) listener();
    })();
    return inFlight;
  };

  const ask = () => fireAndForget(refresh(), 'feature-flags');
  ask();
  (options.watch ?? watchWindow)(ask);

  const read = (key: FlagKey) => {
    const current = answer();
    if (!current) return undefined;
    return Object.hasOwn(current.flags, key) ? current.flags[key] : false;
  };

  return {
    // flagPig counts no exposures.
    read,
    peek: read,
    payload: () => undefined,
    loaded,
    unreachable,
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}
