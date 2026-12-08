import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { connectV2 } from '@core/constant/featureFlags';
import type { Accessor } from 'solid-js';

/**
 * Whether the `connect-v2` flag is on for the signed-in user: their apps come
 * from the connector service and Macro's own integrations, and the catalog
 * the server returns is the whole list of apps to connect. Off while the flag
 * loads or can't be read, as the server counts a failed read.
 */
export function useConnectV2Enabled(): Accessor<boolean> {
  const flag = useFeatureFlag(connectV2);
  return () => !flag().loading && flag().enabled;
}
