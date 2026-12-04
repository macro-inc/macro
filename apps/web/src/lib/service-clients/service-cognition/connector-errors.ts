import type { ResultError } from '@core/util/result';
import { type BaseFetchErrorCode, statusError } from '@core/util/safeFetch';
import { ResultAsync } from 'neverthrow';
import { z } from 'zod';
import { UpstreamErrorCode } from './generated/schemas/upstreamErrorCode';

/**
 * A connector route failed because a provider the connections go through is
 * down or throttling: the server answered 502 or 503 with an
 * `UpstreamErrorResponse`. Trying again in a few minutes can help.
 */
export const CONNECTOR_UPSTREAM_UNAVAILABLE = 'CONNECTOR_UPSTREAM_UNAVAILABLE';

export type ConnectorErrorCode =
  | BaseFetchErrorCode
  | typeof CONNECTOR_UPSTREAM_UNAVAILABLE;

const UPSTREAM_ERROR_RESPONSE = z.object({
  code: z.enum(UpstreamErrorCode),
  message: z.string(),
});

/**
 * A connector route's failed answer: a provider's outage as
 * `CONNECTOR_UPSTREAM_UNAVAILABLE`, anything else (a gateway's own 502 or
 * 503 included) as its status says.
 */
export async function connectorErrorResponse(
  response: Response
): Promise<ResultError<ConnectorErrorCode>> {
  if (response.status !== 502 && response.status !== 503)
    return statusError(response.status);
  const body = await ResultAsync.fromPromise(response.clone().json(), () => ({
    kind: 'invalid-json' as const,
  }));
  const outage = body.isOk()
    ? UPSTREAM_ERROR_RESPONSE.safeParse(body.value)
    : undefined;
  if (!outage?.success) return statusError(response.status);
  return {
    code: CONNECTOR_UPSTREAM_UNAVAILABLE,
    message: outage.data.message,
  };
}
