import { anyAbortSignal } from '@core/util/abort-signal';
import { debouncedDependent } from '@core/util/debounce';
import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import {
  type EmailCorrespondentOperator,
  type EmailCorrespondentSuggestion,
  type EmailCorrespondentSuggestionsRequest,
  searchClient,
} from '@service-search/client';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import { type Accessor, createEffect, createMemo, onCleanup } from 'solid-js';
import { assertQueryAccount, type QueryAccount } from '../auth/account-scope';
import { useQueryAccount } from '../auth/use-query-account';
import { queryReadyGate } from '../gate';
import { emailKeys } from './keys';

export const EMAIL_CORRESPONDENTS_DEBOUNCE_MS = 150;
const EMAIL_CORRESPONDENTS_LIMIT = 10;
const EMAIL_CORRESPONDENTS_STALE_TIME = 30_000;
const MAX_CORRESPONDENT_QUERY_CHARS = 256;
const ALPHANUMERIC_CHAR = /[\p{Alphabetic}\p{N}]/gu;
const NON_ALPHANUMERIC_SPLIT = /[^\p{Alphabetic}\p{N}]+/u;
const EMPTY_CORRESPONDENTS: readonly EmailCorrespondentSuggestion[] = [];

function countAlphanumericChars(text: string): number {
  return text.match(ALPHANUMERIC_CHAR)?.length ?? 0;
}

function isNoreplySpellingPrefix(lowerQuery: string): boolean {
  return (
    (lowerQuery.length >= 3 && 'noreply'.startsWith(lowerQuery)) ||
    (lowerQuery.length >= 4 && 'no-reply'.startsWith(lowerQuery))
  );
}

/**
 * Mirrors `opensearch_types::search::emails::has_min_correspondent_query_length`
 * so 1- and 2-character inputs rely on instant local people suggestions without
 * firing HTTP or OpenSearch requests.
 */
export function hasMinCorrespondentQueryLength(rawQuery: string): boolean {
  const lower = rawQuery.trim().toLowerCase();
  if (!lower) return false;

  if (lower.startsWith('@')) {
    const domain = lower.replace(/^@+/, '').trim();
    if (!domain || /\s/u.test(domain)) return false;
    return domain
      .split(NON_ALPHANUMERIC_SPLIT)
      .some((word) => [...word].length >= 3);
  }

  const atIndex = lower.indexOf('@');
  if (atIndex !== -1) {
    if (/\s/u.test(lower)) return false;
    const localAlnum = countAlphanumericChars(lower.slice(0, atIndex));
    const totalAlnum = countAlphanumericChars(lower);
    return localAlnum >= 2 || (localAlnum >= 1 && totalAlnum >= 3);
  }

  const totalAlnum = countAlphanumericChars(lower);
  if (totalAlnum < 3) return false;
  return (
    lower.split(NON_ALPHANUMERIC_SPLIT).some((word) => [...word].length >= 3) ||
    isNoreplySpellingPrefix(lower)
  );
}

export type FetchEmailCorrespondents = (
  request: EmailCorrespondentSuggestionsRequest,
  signal: AbortSignal
) => Promise<readonly EmailCorrespondentSuggestion[]>;

export const fetchEmailCorrespondentsFromService: FetchEmailCorrespondents =
  async (request, signal) => {
    const response = await throwOnErr(() =>
      searchClient.suggestEmailCorrespondents(request, { signal })
    );
    return response.results;
  };

type InFlightTracker = {
  current?: { key: string; controller: AbortController };
};

function takeInFlightSignal(
  tracker: InFlightTracker,
  key: string,
  querySignal: AbortSignal
): AbortSignal {
  if (tracker.current) {
    tracker.current.controller.abort();
  }
  const controller = new AbortController();
  tracker.current = { key, controller };
  return anyAbortSignal([querySignal, controller.signal]);
}

function abortStaleInFlight(tracker: InFlightTracker, activeKey: string) {
  if (tracker.current && tracker.current.key !== activeKey) {
    tracker.current.controller.abort();
    tracker.current = undefined;
  }
}

export function emailCorrespondentsQueryOptions(
  account: QueryAccount | undefined,
  operator: EmailCorrespondentOperator,
  query: string,
  enabled: boolean,
  tracker: InFlightTracker,
  fetcher: FetchEmailCorrespondents = fetchEmailCorrespondentsFromService,
  enforceSessionAccount = true
) {
  const requestKey = `${account?.userId ?? ''}:${operator}:${query}`;
  return queryOptions({
    queryKey: emailKeys.correspondents(account?.userId, operator, query)
      .queryKey,
    queryFn: async ({
      signal,
    }): Promise<readonly EmailCorrespondentSuggestion[]> => {
      if (enforceSessionAccount) assertQueryAccount(account);
      else if (!account)
        throw new Error('Correspondent lookup requires account');
      const combinedSignal = takeInFlightSignal(tracker, requestKey, signal);
      combinedSignal.throwIfAborted();
      const results = await Telemetry.span(
        'email.search_correspondents.fetch',
        async (span) => {
          span.setAttr('email.search_correspondents.operator', operator);
          const rows = await fetcher(
            {
              operator,
              query,
              limit: EMAIL_CORRESPONDENTS_LIMIT,
            },
            combinedSignal
          );
          span.setAttr('email.search_correspondents.count', rows.length);
          return rows;
        }
      );
      combinedSignal.throwIfAborted();
      if (enforceSessionAccount) assertQueryAccount(account);
      return results;
    },
    enabled: !!account && enabled,
    staleTime: EMAIL_CORRESPONDENTS_STALE_TIME,
    refetchOnWindowFocus: false,
    retryOnMount: false,
    retry: false,
  });
}

export function createEmailSearchCorrespondents(options: {
  account: Accessor<QueryAccount | undefined>;
  operator: Accessor<EmailCorrespondentOperator | undefined>;
  query: Accessor<string>;
  enabled: Accessor<boolean>;
  fetcher?: FetchEmailCorrespondents;
  debounceMs?: number;
  enforceSessionAccount?: boolean;
}): Accessor<readonly EmailCorrespondentSuggestion[]> {
  const tracker: InFlightTracker = {};
  onCleanup(() => {
    tracker.current?.controller.abort();
    tracker.current = undefined;
  });

  const rawInput = createMemo(
    (): { operator: EmailCorrespondentOperator; query: string } | undefined => {
      if (!options.enabled()) return undefined;
      const operator = options.operator();
      const trimmed = options.query().trim();
      if (
        !operator ||
        !trimmed ||
        trimmed.length > MAX_CORRESPONDENT_QUERY_CHARS ||
        !hasMinCorrespondentQueryLength(trimmed)
      ) {
        return undefined;
      }
      return { operator, query: trimmed };
    },
    undefined,
    {
      equals: (prev, next) =>
        prev?.operator === next?.operator && prev?.query === next?.query,
    }
  );

  // Immediately abort any in-flight request when the raw typed keystroke changes,
  // without waiting for the debounce timer to fire.
  createEffect(() => {
    const current = rawInput();
    const userId = options.account()?.userId ?? '';
    const activeKey = current
      ? `${userId}:${current.operator}:${current.query}`
      : '';
    abortStaleInFlight(tracker, activeKey);
  });

  const debounceMs = options.debounceMs ?? EMAIL_CORRESPONDENTS_DEBOUNCE_MS;
  const settledInput =
    debounceMs > 0 ? debouncedDependent(rawInput, debounceMs) : rawInput;

  const isSettled = () => {
    const raw = rawInput();
    const settled = settledInput();
    return (
      !!raw &&
      !!settled &&
      raw.operator === settled.operator &&
      raw.query === settled.query
    );
  };

  const query = useQuery(() => {
    const settled = settledInput();
    return emailCorrespondentsQueryOptions(
      options.account(),
      settled?.operator ?? 'from',
      settled?.query ?? '',
      isSettled(),
      tracker,
      options.fetcher ?? fetchEmailCorrespondentsFromService,
      options.enforceSessionAccount ?? true
    );
  });

  return createMemo(() => {
    if (!isSettled() || !queryReadyGate(query)) return EMPTY_CORRESPONDENTS;
    return query.data;
  });
}

export function useEmailSearchCorrespondents(options: {
  operator: Accessor<EmailCorrespondentOperator | undefined>;
  query: Accessor<string>;
  enabled: Accessor<boolean>;
}): Accessor<readonly EmailCorrespondentSuggestion[]> {
  const account = useQueryAccount();
  return createEmailSearchCorrespondents({
    account,
    operator: options.operator,
    query: options.query,
    enabled: options.enabled,
  });
}
