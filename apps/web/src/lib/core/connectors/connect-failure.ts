import { t } from '@app/lib/i18n';
import {
  isFeatureEnabled,
  pipedreamOutageBanner,
} from '@core/constant/featureFlags';
import { thrownResultErrorHasCode } from '@core/util/result';
import {
  CONNECTOR_MISCONFIGURED,
  CONNECTOR_RECONNECT_REQUIRED,
  CONNECTOR_UPSTREAM_UNAVAILABLE,
} from '@service-cognition/connector-errors';

/** A connect that failed: what was rejected, and what was being connected. */
export type ConnectFailure = {
  /** What `connectConnector` rejected with. */
  error: unknown;
  /** The connector key (`app/<slug>` or `server/<url>`). */
  key: string;
  /** What users know the app or server as, never its slug. */
  name: string;
};

/**
 * Whether connecting failed because the service Macro connects apps through
 * is down or throttling (the server answered 503 with an
 * `UpstreamErrorResponse`), so trying again in a few minutes can help.
 */
export function isConnectUnavailable(error: unknown): boolean {
  return thrownResultErrorHasCode(error, CONNECTOR_UPSTREAM_UNAVAILABLE);
}

/**
 * What to tell the user when connecting fails. A provider outage the server
 * reported says the app can't be connected right now; a connect the server
 * refused says whether it is Macro's to fix or the user's to redo. While the outage flag
 * is on, any catalog app's failure says the provider is down (servers added
 * by URL don't go through it). Anything else is the surface's `fallback`.
 */
export function connectFailureMessage(
  failure: ConnectFailure,
  fallback: string
): string {
  if (isConnectUnavailable(failure.error))
    return t('settingsIntegrations.connectUnavailable', { name: failure.name });
  if (thrownResultErrorHasCode(failure.error, CONNECTOR_MISCONFIGURED))
    return t('settingsIntegrations.connectMisconfigured', {
      name: failure.name,
    });
  if (thrownResultErrorHasCode(failure.error, CONNECTOR_RECONNECT_REQUIRED))
    return t('settingsIntegrations.connectAgain', { name: failure.name });
  if (failure.key.startsWith('app/') && isFeatureEnabled(pipedreamOutageBanner))
    return t('settingsIntegrations.pipedreamConnectFailed');
  return fallback;
}
