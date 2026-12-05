import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import type { SafeFetchInit } from '@core/util/safeFetch';
import type { TranslateRequest } from './generated/schemas/translateRequest';

/** Display-only translation; the server validates and caches each text segment. */
export function translateSegments(
  request: TranslateRequest,
  init: Pick<SafeFetchInit, 'signal'>
) {
  return fetchWithToken<unknown[]>(
    `${SERVER_HOSTS['cognition-service']}/translate/segments`,
    {
      method: 'POST',
      body: JSON.stringify(request),
      signal: init.signal,
    }
  );
}
