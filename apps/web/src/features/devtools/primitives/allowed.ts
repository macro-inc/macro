import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableDevtools } from '@core/constant/featureFlags';
import { PERMISSION_IDS } from '@core/constant/permissions';
import { useHasPermission, useUserContext } from '@core/context/user';
import type { Accessor } from 'solid-js';

/** `loading` until PostHog and the user's permissions have answered. */
export type DevtoolsGate = 'loading' | 'allowed' | 'denied';

/**
 * Whether this user may use devtools. Every devtools entry point asks here,
 * and nowhere else decides.
 *
 * The flag must be on. Then either the build forces devtools on (dev mode, or
 * VITE_ENABLE_DEVTOOLS=true in a preview build), or the user has the admin
 * panel permission.
 */
export function useDevtoolsGate(): Accessor<DevtoolsGate> {
  const flag = useFeatureFlag(enableDevtools);
  const hasAdminPanel = useHasPermission(PERMISSION_IDS.WRITE_ADMIN_PANEL);
  const user = useUserContext();

  return () => {
    if (flag().loading) return 'loading';
    if (!flag().enabled) return 'denied';
    if (enableDevtools.override === true || hasAdminPanel()) return 'allowed';
    // Unknown while user info loads, and after a load that failed.
    return user.isAuthenticated() === undefined ? 'loading' : 'denied';
  };
}

/** `useDevtoolsGate` as a yes or no: false while it is loading. */
export function useDevtoolsAllowed(): Accessor<boolean> {
  const gate = useDevtoolsGate();
  return () => gate() === 'allowed';
}
