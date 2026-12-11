import { analytics } from '@app/lib/analytics';
import { SERVER_HOSTS } from '@core/constant/servers';
import { declaredDevValue, type FlagKey } from './declared';
import { createFlagPigFlagSource } from './flagpig-source';
import { createPostHogFlagSource } from './posthog-source';

/**
 * Where remote feature flags come from: PostHog in deployed builds, the local
 * stack's flagPig when `VITE_FEATURE_FLAGS_SOURCE=flagpig`. `useFeatureFlag`,
 * `ShowFeatureFlag` and `isFeatureEnabled` read flags only through it.
 *
 * Reads are Solid signals: inside a reactive scope they re-run when an answer
 * changes, so a flip shows without a reload.
 *
 * The build's source takes only declared keys (`FlagKey`), so a read of an
 * undeclared key fails to compile; the PostHog and flagPig adapters take any
 * string (`FeatureFlagSource<string>`).
 */
export type FeatureFlagSource<Key extends string = FlagKey> = {
  /** The flag's value, or `undefined` while the source has no answer for it. */
  read(key: Key): boolean | undefined;
  /**
   * `read` for a look that is not a use (devtools listing flags): PostHog
   * counts no exposure, so the user is not counted in the flag's experiment.
   */
  peek(key: Key): boolean | undefined;
  /** The flag's PostHog payload; flagPig has none (on/off only). */
  payload(key: Key): unknown;
  /**
   * Whether the source has answered, or given up (an unreachable source
   * counts as answered, every flag off). Until then a flag is loading, not off.
   */
  loaded(): boolean;
  /** Whether the last fetch got no answer at all (blocked, offline, down). */
  unreachable(): boolean;
  /**
   * Calls `listener` once each answer (failed or not) has been applied;
   * returns the unsubscribe.
   */
  subscribe(listener: () => void): () => void;
};

export type FeatureFlagSourceKind = 'posthog' | 'flagpig';

/** `VITE_FEATURE_FLAGS_SOURCE=flagpig` selects flagPig; anything else PostHog. */
export function featureFlagSourceKind(
  configured: string | undefined
): FeatureFlagSourceKind {
  return configured === 'flagpig' ? 'flagpig' : 'posthog';
}

/**
 * `source` with the declared `dev` values (`feature-flags.json`) answered
 * first: a development-mode build against PostHog (hosted dev, previews, the
 * Vite dev server on hosted dev) reads those flags from the file, as its old
 * build-time defaults did, and asks PostHog for the rest.
 */
export function withDeclaredDevValues<Key extends string>(
  source: FeatureFlagSource<Key>,
  devValue: (key: Key) => boolean | undefined = declaredDevValue
): FeatureFlagSource<Key> {
  return {
    ...source,
    read: (key) => devValue(key) ?? source.read(key),
    peek: (key) => devValue(key) ?? source.peek(key),
  };
}

function createConfiguredSource(): FeatureFlagSource {
  const kind = featureFlagSourceKind(import.meta.env.VITE_FEATURE_FLAGS_SOURCE);
  if (kind === 'posthog') {
    const posthog = createPostHogFlagSource(analytics.posthog);
    return import.meta.env.MODE === 'development'
      ? withDeclaredDevValues(posthog)
      : posthog;
  }

  const host = SERVER_HOSTS.flagpig;
  if (!host) {
    throw new Error(
      'VITE_FEATURE_FLAGS_SOURCE=flagpig needs a local flagPig: set VITE_LOCAL_SERVERS to ALL or list flagpig'
    );
  }
  return createFlagPigFlagSource({ host });
}

let configuredSource: FeatureFlagSource | undefined;

/** The build's one feature-flag source, created on first read. */
export function featureFlagSource(): FeatureFlagSource {
  configuredSource ??= createConfiguredSource();
  return configuredSource;
}
