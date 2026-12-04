import { t } from '@app/lib/i18n';
import { thrownResultErrorHasCode } from '@core/util/result';
import { CONNECTOR_UPSTREAM_UNAVAILABLE } from '@service-cognition/connector-errors';

/**
 * Whether connecting failed because the service Macro connects apps through
 * is down or throttling for now, so trying again in a few minutes can help.
 */
export function isConnectUnavailable(error: unknown): boolean {
  return thrownResultErrorHasCode(error, CONNECTOR_UPSTREAM_UNAVAILABLE);
}

/**
 * What to tell the user when connecting `name` (what they know the app or
 * server as) fails with `error`, as `connectConnector` rejects.
 */
export function connectFailureMessage(error: unknown, name: string): string {
  return isConnectUnavailable(error)
    ? t('connectors.connectUnavailable', { name })
    : t('connectors.connectFailed', { name });
}
