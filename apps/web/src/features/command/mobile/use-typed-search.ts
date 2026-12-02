import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableSearchOperators } from '@core/constant/featureFlags';

/**
 * Phone Search's field reads search operators, with their pills, drawing and
 * tips; otherwise its category pills pick what it searches.
 */
export function useTypedSearch() {
  const flag = useFeatureFlag(enableSearchOperators);
  return () => flag().enabled;
}
