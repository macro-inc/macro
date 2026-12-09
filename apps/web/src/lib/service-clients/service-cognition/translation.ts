import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import type { SafeFetchInit } from '@core/util/safeFetch';
import type { TranslateRequest } from './generated/schemas/translateRequest';
import type { TranslateResponse } from './generated/schemas/translateResponse';

/** Display-only translation of a stored message; the server loads, checks and caches it. */
export function translateMessage(
  request: TranslateRequest,
  init: Pick<SafeFetchInit, 'signal'>
) {
  return fetchWithToken<TranslateResponse>(
    `${SERVER_HOSTS['cognition-service']}/translate`,
    {
      method: 'POST',
      body: JSON.stringify(request),
      signal: init.signal,
    }
  );
}
