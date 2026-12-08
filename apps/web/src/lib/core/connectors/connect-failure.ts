import { t } from '@app/lib/i18n';
import {
  isFeatureEnabled,
  pipedreamOutageBanner,
} from '@core/constant/featureFlags';

/**
 * What to tell the user when connecting fails. While the connections
 * provider is down (the outage flag is on), an app from the catalog fails
 * because of it, so say so instead of the surface's own message. Servers
 * added by URL don't go through that provider and keep `fallback`.
 */
export function connectFailureMessage(key: string, fallback: string): string {
  if (key.startsWith('app/') && isFeatureEnabled(pipedreamOutageBanner))
    return t('settingsIntegrations.pipedreamConnectFailed');
  return fallback;
}
