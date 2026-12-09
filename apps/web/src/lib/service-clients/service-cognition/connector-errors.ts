import type { ResultError } from '@core/util/result';
import { type BaseFetchErrorCode, statusError } from '@core/util/safeFetch';
import { ResultAsync } from 'neverthrow';
import { match } from 'ts-pattern';
import { z } from 'zod';
import { ConnectErrorCode } from './generated/schemas/connectErrorCode';
import { UpstreamErrorCode } from './generated/schemas/upstreamErrorCode';

/**
 * A connector route failed because a provider the connections go through is
 * down or throttling: the server answered 502 or 503 with an
 * `UpstreamErrorResponse`. Trying again in a few minutes can help.
 */
export const CONNECTOR_UPSTREAM_UNAVAILABLE = 'CONNECTOR_UPSTREAM_UNAVAILABLE';

/**
 * The connection service refused how Macro asked to connect (the server
 * answered 502 `connect_misconfigured`): nothing the user does fixes it.
 */
export const CONNECTOR_MISCONFIGURED = 'CONNECTOR_MISCONFIGURED';

/**
 * The user's consent was declined, expired or stopped working (the server
 * answered `reconnect_required`): connecting again can fix it.
 */
export const CONNECTOR_RECONNECT_REQUIRED = 'CONNECTOR_RECONNECT_REQUIRED';

export type ConnectorErrorCode =
  | BaseFetchErrorCode
  | typeof CONNECTOR_UPSTREAM_UNAVAILABLE
  | typeof CONNECTOR_MISCONFIGURED
  | typeof CONNECTOR_RECONNECT_REQUIRED;

const UPSTREAM_ERROR_RESPONSE = z.object({
  code: z.enum(UpstreamErrorCode),
  message: z.string(),
});

const CONNECT_ERROR_RESPONSE = z.object({
  code: z.enum(ConnectErrorCode),
  message: z.string(),
});

/** The statuses a connect failure with a code is answered with. */
const CODED_STATUSES = new Set([400, 409, 502, 503]);

/**
 * A connector route's failed answer: a provider's outage as
 * `CONNECTOR_UPSTREAM_UNAVAILABLE`, a connect the server explains by its code,
 * anything else (a gateway's own 502 or 503 included) as its status says.
 */
export async function connectorErrorResponse(
  response: Response
): Promise<ResultError<ConnectorErrorCode>> {
  if (!CODED_STATUSES.has(response.status)) return statusError(response.status);
  const body = await ResultAsync.fromPromise(response.clone().json(), () => ({
    kind: 'invalid-json' as const,
  }));
  if (body.isErr()) return statusError(response.status);
  const outage = UPSTREAM_ERROR_RESPONSE.safeParse(body.value);
  if (outage.success)
    return {
      code: CONNECTOR_UPSTREAM_UNAVAILABLE,
      message: outage.data.message,
    };
  const refusal = CONNECT_ERROR_RESPONSE.safeParse(body.value);
  if (!refusal.success) return statusError(response.status);
  return {
    code: match(refusal.data.code)
      .returnType<ConnectorErrorCode>()
      .with('connect_misconfigured', () => CONNECTOR_MISCONFIGURED)
      .with('reconnect_required', () => CONNECTOR_RECONNECT_REQUIRED)
      .exhaustive(() => statusError(response.status).code),
    message: refusal.data.message,
  };
}
