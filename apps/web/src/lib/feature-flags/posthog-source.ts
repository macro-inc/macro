import { fireAndForget } from '@core/util/fireAndForget';
import type { JsonType, PostHog } from 'posthog-js';
import { createSignal, startTransition } from 'solid-js';
import type { FeatureFlagSource } from './source';

/** The parts of posthog-js that flags use. */
type PostHogFlags = {
  __loaded: boolean;
  featureFlags?: { getFlags(): string[] };
  isFeatureEnabled(
    key: string,
    options?: { send_event?: boolean }
  ): boolean | undefined;
  getFeatureFlagPayload(key: string): JsonType;
  onFeatureFlags: PostHog['onFeatureFlags'];
};

/** Flags from posthog-js, which the analytics module starts in deployed builds. */
export function createPostHogFlagSource(
  posthog: PostHogFlags
): FeatureFlagSource<string> {
  // PostHog only reports flags once `/flags` answers, but it already serves
  // the flags it cached on the previous visit. Starting from that cache means
  // returning users paint flagged UI once, not flags-off first and then again
  // when the answer lands (e.g. soup lists reloading on a transport swap).
  const cachedFlags = posthog.featureFlags?.getFlags() ?? [];
  // The SDK is not reactive: each answer bumps this so reads re-run, including
  // answers that leave the enabled flag list unchanged.
  const [answers, setAnswers] = createSignal(undefined, { equals: false });
  // A build that never starts PostHog (no API key, or the Vite dev server)
  // never fetches flags, so no answer will come: it starts where an
  // unreachable PostHog ends up, every flag off.
  const started = posthog.__loaded;
  // Distinguishes "flags not fetched yet" from "no flags enabled": both leave
  // the flag list empty, but destructive flag-off fallbacks (e.g.
  // RedirectSplit) must not fire before the answer arrives. Set even on
  // errorsLoading so a PostHog outage degrades to flags-off, not a hang.
  const [loaded, setLoaded] = createSignal(!started || cachedFlags.length > 0);
  const [unreachable, setUnreachable] = createSignal(!started);
  const listeners = new Set<() => void>();

  const applyAnswer = async (failed: boolean) => {
    // Flags usually arrive after first paint and swap flagged subtrees, often
    // to lazy views. A transition keeps the painted UI until the new one is
    // ready instead of flashing Suspense fallbacks in between.
    await startTransition(() => {
      // Order matters: signals propagate synchronously, so `loaded` must only
      // flip after the answer is in place, or flag-off fallbacks fire first.
      if (!failed) setAnswers();
      setUnreachable(failed);
      setLoaded(true);
    });
    for (const listener of listeners) listener();
  };

  posthog.onFeatureFlags((_flags, _variants, ctx) =>
    fireAndForget(applyAnswer(ctx?.errorsLoading === true), 'feature-flags')
  );

  return {
    read: (key) => {
      answers();
      return posthog.isFeatureEnabled(key);
    },
    peek: (key) => {
      answers();
      return posthog.isFeatureEnabled(key, { send_event: false });
    },
    payload: (key) => {
      answers();
      return posthog.getFeatureFlagPayload(key);
    },
    loaded,
    unreachable,
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}
