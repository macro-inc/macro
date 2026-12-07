import type { ConnectorCallback } from '@core/connectors/callback-params';
import { cognitionApiServiceClient } from '@service-cognition/client';
import { invalidateConnectors, upsertConnector } from './connectors';

export type CallbackOutcome = 'connected' | 'failed';

/** Sessions this page already confirmed or refused: a code is spent once. */
const spent = new Set<string>();

/**
 * Have the server record the connection a hosted connect flow made, with the
 * session and one-time code it returned. Call only while a user is signed
 * in: the server completes it only for the user who began the flow. A flow
 * that failed (no code) and a session already used post nothing.
 */
export async function confirmConnectorCallback(
  callback: ConnectorCallback
): Promise<CallbackOutcome> {
  if (!callback.confirm || spent.has(callback.session)) return 'failed';
  spent.add(callback.session);
  const result = await cognitionApiServiceClient.completeConnectorConnect({
    key: callback.key,
    account: callback.account,
    session: callback.session,
    confirm: callback.confirm,
  });
  if (result.isErr()) return 'failed';
  upsertConnector(result.value, callback.account);
  await invalidateConnectors(callback.account);
  return result.value.status === 'connected' ? 'connected' : 'failed';
}
