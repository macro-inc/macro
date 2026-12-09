import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { connectV2 } from '@core/constant/featureFlags';
import type { Accessor } from 'solid-js';

/** The `connect-v2` flag for the signed-in user, while PostHog answers. */
export type ConnectV2State = 'loading' | 'on' | 'off';

/**
 * The `connect-v2` flag with its loading state, for a surface that must show
 * nothing until it knows which side the user is on.
 */
export function useConnectV2State(): Accessor<ConnectV2State> {
  const flag = useFeatureFlag(connectV2);
  return () => {
    if (flag().loading) return 'loading';
    return flag().enabled ? 'on' : 'off';
  };
}

/**
 * Whether the `connect-v2` flag is on for the signed-in user: their apps come
 * from the connector service and Macro's own integrations, and the catalog
 * the server returns is the whole list of apps to connect. Off while the flag
 * loads or can't be read, as the server counts a failed read.
 */
export function useConnectV2Enabled(): Accessor<boolean> {
  const state = useConnectV2State();
  return () => state() === 'on';
}
