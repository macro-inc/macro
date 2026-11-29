/**
 * Starts one stream of the streamed sync on a cache host. The server plans the
 * pass's lanes from the cache's saved lane state, which the host sends with
 * the request along with this build's lane documents (`lane-queries.ts`); the
 * host opens the stream and writes it. This module only adds the request's
 * URL, headers and documents to what the caller asks for.
 */
import { fetchToken } from '@core/auth/session-refresh';
import { ENABLE_BEARER_TOKEN_AUTH } from '@core/constant/featureFlags';
import { SERVER_HOSTS } from '@core/constant/servers';
import type {
  SyncHost,
  SyncRunOutcome,
  SyncStartArgs,
} from '@graphql-cache/sync-protocol';
import { getMacroApiToken } from '@service-auth/fetch';
import { mailCacheProfile } from '@service-storage/mail-cache-profile';
import { syncLaneQueries } from './lane-queries';

/** What the caller decides about a stream; the rest is the request's. */
export type SyncStreamStart = Omit<
  SyncStartArgs,
  'url' | 'headers' | 'queries'
>;

/** The GraphQL transport's mail profile and, when it uses one, bearer token. */
async function syncRequestHeaders(): Promise<Record<string, string>> {
  const mail = await mailCacheProfile();
  const headers: Record<string, string> = {
    'x-macro-mail-cache-profile': mail.profile,
  };
  if (ENABLE_BEARER_TOKEN_AUTH) {
    headers.authorization = `Bearer ${await getMacroApiToken()}`;
  }
  return headers;
}

const ABORTED: SyncRunOutcome = { ok: false, failure: { kind: 'aborted' } };

/**
 * Runs one stream, sending `traceHeaders` (the caller's trace context) with
 * the request. A pass with nothing left to sync ends complete. Once `signal`
 * aborts it starts no run: the caller's `syncStop` has already found none to
 * stop, so a run started after it would have no owner.
 *
 * A 401 refreshes the session cookie before it is returned, as the GraphQL
 * transport does, so the caller's retry carries the new one (the native host
 * shares the webview's cookie jar). A bearer token is read again on every
 * stream, and `getMacroApiToken` replaces an expired one.
 */
export async function startSyncStream(
  host: SyncHost,
  start: SyncStreamStart,
  traceHeaders: Record<string, string>,
  signal: AbortSignal
): Promise<SyncRunOutcome> {
  if (signal.aborted) return ABORTED;
  const requestHeaders = await syncRequestHeaders();
  if (signal.aborted) return ABORTED;

  const outcome = await host.syncStart({
    ...start,
    // Sibling of the `/items/soup/graphql` endpoint the GraphQL transport uses.
    url: `${SERVER_HOSTS['document-storage-service']}/items/soup/graphql/stream`,
    headers: { ...requestHeaders, ...traceHeaders },
    queries: syncLaneQueries(),
  });
  if (
    !ENABLE_BEARER_TOKEN_AUTH &&
    !outcome.ok &&
    outcome.failure.kind === 'http' &&
    outcome.failure.status === 401
  ) {
    // A refresh that fails leaves the retry to 401 again: the session is
    // over, and the app signs out through its other requests.
    await fetchToken(signal);
  }
  return outcome;
}
