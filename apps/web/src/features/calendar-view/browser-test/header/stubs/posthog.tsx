import type { JSX } from 'solid-js';

export * from '../../../../../lib/analytics/posthog';

// Every rollout is off: the sidebar shows the sections everyone has.
export function useFeatureFlag() {
  return () => ({ enabled: false, loading: false });
}
export function ShowFeatureFlag(props: { fallback?: JSX.Element }) {
  return <>{props.fallback}</>;
}
