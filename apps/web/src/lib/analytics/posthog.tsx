import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { featureFlagSource } from '@app/lib/feature-flags/source';
import type { RemoteFlag } from '@core/constant/featureFlags';
import { createAssertedContextProvider } from '@core/context/createContext';
import type { JsonType } from 'posthog-js';
import { type Accessor, createMemo, type JSX, Show } from 'solid-js';

export const [PosthogProvider, usePosthog, useOptionalPosthog] =
  createAssertedContextProvider('PosthogProvider', () => {
    const analytics = useAnalytics();
    const flags = featureFlagSource();

    return {
      instance: analytics.posthog,
      /** Whether the feature-flag source has answered (see `FeatureFlagSource`). */
      flagsLoaded: flags.loaded,
    };
  });

type FeatureFlagResult<T> = {
  enabled: boolean;
  payload: T;
  loading: boolean;
};

type FeatureFlagOpts<T> = {
  fallbackPayload?: T;
  /**
   * Treat the flag as on when the flag source could not be reached and holds
   * no earlier answer for it; an answer of "off" still wins. For pages
   * anonymous visitors depend on, which a blocked flag request must not take
   * down.
   */
  enabledWhenUnreachable?: boolean;
};

/** A remote flag, read reactively from the build's `FeatureFlagSource`. */
export function useFeatureFlag<T extends JsonType>(
  flag: RemoteFlag,
  opts?: FeatureFlagOpts<T>
): Accessor<FeatureFlagResult<T | undefined>> {
  const flags = featureFlagSource();

  return createMemo(
    () => {
      const fallbackPayload = opts?.fallbackPayload;

      if (!flags.loaded()) {
        return { enabled: false, payload: fallbackPayload, loading: true };
      }

      const unreachableDefault =
        opts?.enabledWhenUnreachable === true && flags.unreachable();

      return {
        enabled: flags.read(flag.key) ?? unreachableDefault,
        payload: (flags.payload(flag.key) as T | undefined) ?? fallbackPayload,
        loading: false,
      };
    },
    undefined,
    {
      equals: (prev, next) =>
        prev.enabled === next.enabled &&
        prev.payload === next.payload &&
        prev.loading === next.loading,
    }
  );
}

type ShowFeatureFlagProps<T> = {
  flag: RemoteFlag;
  fallback?: JSX.Element;
  fallbackPayload?: T;
  children: JSX.Element;
};

export const ShowFeatureFlag = <T extends JsonType>(
  props: ShowFeatureFlagProps<T>
) => {
  const flag = useFeatureFlag(props.flag, {
    fallbackPayload: props.fallbackPayload,
  });

  return (
    <Show when={flag().enabled} fallback={props.fallback}>
      {props.children}
    </Show>
  );
};
