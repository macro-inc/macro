import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableDevtools } from '@core/constant/featureFlags';
import { PERMISSION_IDS } from '@core/constant/permissions';
import { useHasPermission } from '@core/context/user';
import type { Accessor } from 'solid-js';

/**
 * Whether this user may use devtools. Every devtools entry point asks here,
 * and nowhere else decides.
 *
 * The flag must be on. Then either the build forces devtools on (dev mode, or
 * VITE_ENABLE_DEVTOOLS=true in a preview build), or the user has the admin
 * panel permission. False while PostHog has not answered.
 */
export function useDevtoolsAllowed(): Accessor<boolean> {
  const flag = useFeatureFlag(enableDevtools);
  const hasAdminPanel = useHasPermission(PERMISSION_IDS.WRITE_ADMIN_PANEL);

  return () => {
    if (!flag().enabled) return false;
    return enableDevtools.override === true || hasAdminPanel();
  };
}
