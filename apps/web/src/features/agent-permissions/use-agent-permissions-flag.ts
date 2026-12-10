import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableAgentPermissions } from '@core/constant/featureFlags';

/** Whether agent permissions are on for the viewer (a loading flag is off). */
export function useAgentPermissionsFlag() {
  const flag = useFeatureFlag(enableAgentPermissions);
  return () => flag().enabled === true;
}
