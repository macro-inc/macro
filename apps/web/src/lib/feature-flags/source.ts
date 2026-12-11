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
 * Every source, the PostHog and flagPig adapters included, takes only
 * declared keys (`FlagKey`), so a read of an undeclared key fails to compile.
 */
export type FeatureFlagSource = {
  /** The flag's value, or `undefined` while the source has no answer for it. */
  read(key: FlagKey): boolean | undefined;
  /**
   * `read` for a look that is not a use (devtools listing flags): PostHog
   * counts no exposure, so the user is not counted in the flag's experiment.
   */
  peek(key: FlagKey): boolean | undefined;
  /** The flag's PostHog payload; flagPig has none (on/off only). */
  payload(key: FlagKey): unknown;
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
 * Vite dev server on hosted dev) reads a flag's `dev` value when it has one,
 * whatever PostHog says, and asks PostHog for the rest. Hosted dev's services
 * read `dev` the same way (`FlagSnapshot::in_hosted_dev`).
 */
export function withDeclaredDevValues(
  source: FeatureFlagSource,
  devValue: (key: FlagKey) => boolean | undefined = declaredDevValue
): FeatureFlagSource {
  return {
    ...source,
    read: (key) => devValue(key) ?? source.read(key),
    peek: (key) => devValue(key) ?? source.peek(key),
  };
}

/**
 * The build's flag source kind: flagPig on a local stack (where overrides
 * live), PostHog everywhere else.
 */
export function configuredFlagSourceKind(): FeatureFlagSourceKind {
  return featureFlagSourceKind(import.meta.env.VITE_FEATURE_FLAGS_SOURCE);
}

function createConfiguredSource(): FeatureFlagSource {
  const kind = configuredFlagSourceKind();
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
