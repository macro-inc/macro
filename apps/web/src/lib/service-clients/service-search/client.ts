import { SERVER_HOSTS } from '@core/constant/servers';
import { getDefaultTimezone } from '@core/util/cron';
import {
  type FetchWithTokenErrorCode,
  fetchWithToken,
} from '@core/util/fetchWithToken';
import type { ObjectLike, ResultError } from '@core/util/result';
import { type SafeFetchInit, statusError } from '@core/util/safeFetch';
import type { Result } from 'neverthrow';

const searchServiceHost = `${SERVER_HOSTS['document-storage-service']}`;

import type { ChannelSearchRequest } from './generated/models/channelSearchRequest';
import type { ChannelSearchResponse } from './generated/models/channelSearchResponse';
import type { EmailCorrespondentOperator } from './generated/models/emailCorrespondentOperator';
import type { EmailCorrespondentSuggestion } from './generated/models/emailCorrespondentSuggestion';
import type { EmailCorrespondentSuggestionsRequest } from './generated/models/emailCorrespondentSuggestionsRequest';
import type { EmailCorrespondentSuggestionsResponse } from './generated/models/emailCorrespondentSuggestionsResponse';
import type { UnifiedSearchRequest } from './generated/models/unifiedSearchRequest';
import type { UnifiedSearchResponse } from './generated/models/unifiedSearchResponse';

export type {
  ChannelSearchRequest,
  EmailCorrespondentOperator,
  EmailCorrespondentSuggestion,
  EmailCorrespondentSuggestionsRequest,
  EmailCorrespondentSuggestionsResponse,
};

/**
 * Why a search was refused: `OPERATORS_NEED_A_WORD` is a search of operators
 * alone that the service wants a word for, as one from before a sender could
 * list with no word refuses a sender alone.
 */
export type SearchErrorCode = FetchWithTokenErrorCode | 'OPERATORS_NEED_A_WORD';

/** How the service words that refusal, the start of its 400's message. */
const OPERATORS_NEED_A_WORD = 'type a word to search for beside the operators';

export async function searchErrorResponse(
  response: Response
): Promise<ResultError<SearchErrorCode>> {
  if (response.status !== 400) return statusError(response.status);
  const text = await response.text();
  let message = text;
  try {
    const body: unknown = JSON.parse(text);
    if (
      body &&
      typeof body === 'object' &&
      'message' in body &&
      typeof body.message === 'string'
    )
      message = body.message;
  } catch {
    // A proxy's plain-text body is the message.
  }
  return message.startsWith(OPERATORS_NEED_A_WORD)
    ? { code: 'OPERATORS_NEED_A_WORD', message }
    : { code: 'HTTP_ERROR', message: message || 'HTTP error! status: 400' };
}

function searchServiceFetch(
  url: string,
  init?: SafeFetchInit
): Promise<Result<void, ResultError<FetchWithTokenErrorCode>[]>>;
function searchServiceFetch<T extends ObjectLike>(
  url: string,
  init?: SafeFetchInit
): Promise<Result<T, ResultError<FetchWithTokenErrorCode>[]>>;
function searchServiceFetch<T extends ObjectLike = never>(
  url: string,
  init?: SafeFetchInit
):
  | Promise<Result<T, ResultError<FetchWithTokenErrorCode>[]>>
  | Promise<Result<void, ResultError<FetchWithTokenErrorCode>[]>> {
  return fetchWithToken<T>(`${searchServiceHost}${url}`, init);
}

export type SearchParams = {
  cursor?: string | null;
  page_size?: number;
};

export type SearchArgs = {
  params: SearchParams;
  request: UnifiedSearchRequest;
};

type ChannelSearchArgs = {
  params: SearchParams;
  request: ChannelSearchRequest;
};

/** The zone ICU names when it cannot tell the host's. */
const UNKNOWN_TIME_ZONE = 'Etc/Unknown';

const buildSearchQuery = (params: SearchParams) => {
  const qp = new URLSearchParams();
  if (params.page_size !== undefined) {
    qp.append('page_size', params.page_size.toString());
  }
  if (params.cursor) {
    qp.append('cursor', params.cursor);
  }
  const qs = qp.toString();
  return qs ? `?${qs}` : '';
};

export const searchClient = {
  /**
   * Dates typed into the search (`after:`, `newer_than:`) count days in the
   * person's time zone unless the request names another. A browser that
   * cannot tell its zone reports `Etc/Unknown`, which the service refuses, so
   * that search names none and reads dates in UTC.
   */
  async search(args: SearchArgs, init?: SafeFetchInit) {
    const url = `/search${buildSearchQuery(args.params)}`;
    const zone = getDefaultTimezone();
    const request = {
      ...(zone === UNKNOWN_TIME_ZONE ? {} : { time_zone: zone }),
      ...args.request,
    };
    return await fetchWithToken<UnifiedSearchResponse, SearchErrorCode>(
      `${searchServiceHost}${url}`,
      {
        method: 'POST',
        body: JSON.stringify(request),
        ...init,
        errorResponseHandler: searchErrorResponse,
      }
    );
  },

  async searchChannel(args: ChannelSearchArgs, init?: SafeFetchInit) {
    const url = `/search/channel${buildSearchQuery(args.params)}`;
    return (
      await searchServiceFetch<ChannelSearchResponse>(url, {
        method: 'POST',
        body: JSON.stringify(args.request),
        ...init,
      })
    ).map((result) => result);
  },

  async suggestEmailCorrespondents(
    request: EmailCorrespondentSuggestionsRequest,
    init?: SafeFetchInit
  ) {
    return await searchServiceFetch<EmailCorrespondentSuggestionsResponse>(
      '/search/email/correspondents',
      {
        method: 'POST',
        body: JSON.stringify(request),
        ...init,
      }
    );
  },
};
