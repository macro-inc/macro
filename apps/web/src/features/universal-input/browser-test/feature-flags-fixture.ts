/** Deterministic optional editor capabilities; rollout flags are controlled by URL parameters. */
export function useFeatureFlag(flag?: { key: string }) {
  const params = new URLSearchParams(window.location.search);
  return () => ({
    enabled:
      (flag?.key === 'enable-universal-input' &&
        params.has('eligible') &&
        !params.has('no-universal')) ||
      (flag?.key === 'enable-search-operators' && params.has('typed-search')),
    loading: false,
  });
}

export function usePosthog() {
  return { flagsLoaded: () => true };
}

export function ShowFeatureFlag(props: {
  flag?: { key: string };
  children?: import('solid-js').JSX.Element;
  fallback?: import('solid-js').JSX.Element;
}) {
  return useFeatureFlag(props.flag)().enabled ? props.children : props.fallback;
}
