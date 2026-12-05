export * from '../../../../lib/core/constant/featureFlags';

/** Routine sharing, on unless the page says `?flag=off`. */
const SHARING = new URLSearchParams(location.search).get('flag') !== 'off';

export function isFeatureEnabled() {
  return SHARING;
}

export function useFeatureFlag() {
  return () => ({ enabled: SHARING, loading: false, payload: undefined });
}
