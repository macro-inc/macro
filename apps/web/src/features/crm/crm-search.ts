import type { CacheHost, SearchDocumentWire } from '@graphql-cache/index';
import { buildGraphqlEntitiesSoupInput } from '@queries/soup/graphql/entity-input';
import {
  crmAccessAllowed,
  crmAccessAuthority,
} from '@service-storage/crm-access-authority';
import { SoupBackfillDocument } from '@service-storage/graphql/generated/graphql';
import { hydrateGraphqlSoup } from '@service-storage/graphql-soup-fetch';
import type { CompanyProjectionHydration } from './context/crm-sources';
import { materializeCachedGraphqlCrmCompanies as materializeCompanies } from './queries/graphql';

const companyHydration: CompanyProjectionHydration = {
  async hydrateCompanies(ids, signal) {
    const input = buildGraphqlEntitiesSoupInput(
      ids.map((entityId) => ({ entityType: 'COMPANY', entityId }))
    );
    if (input)
      await hydrateGraphqlSoup(SoupBackfillDocument, { input }, { signal });
  },
};
export function materializeCachedGraphqlCrmCompanies(
  cacheHost: Pick<CacheHost, 'readRecordsByKeys'>,
  documents: SearchDocumentWire[],
  signal?: AbortSignal
) {
  return materializeCompanies(cacheHost, documents, companyHydration, signal);
}

import { debouncedDependent } from '@core/util/debounce';
import { queryReadyGate } from '@queries/gate';
import { useSoupItemsQuery } from '@queries/soup/items';
import { validateSearchServiceText } from '@queries/soup/search';
import { useInfiniteQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { crmCompanySearchQueryOptions } from './queries/company-search';
import { useQuickAccessCrmCompaniesQuery as createSuggestions } from './queries/company-suggestions';
import { useQuickAccessCrmContactsQuery as createContactSuggestions } from './queries/contact-quick-access';
export function useQuickAccessCrmCompaniesQuery() {
  return createSuggestions(useSoupItemsQuery, crmAccessAllowed);
}

/** Quick Access feed of visible contacts across the viewer's CRM-enabled teams. */
export function useQuickAccessCrmContactsQuery() {
  return createContactSuggestions(useSoupItemsQuery, crmAccessAllowed);
}

/** Companies the search service matches by name or domain, beyond the
 * companies Quick Access holds. */
export function useCrmCompanySearchSource(
  search: Accessor<string>,
  enabled: Accessor<boolean>
) {
  const query = useInfiniteQuery(() =>
    crmCompanySearchQueryOptions(search(), enabled())
  );
  return {
    companies: () => (queryReadyGate(query) ? query.data : []),
    isLoading: () => query.isLoading,
    // A failed page ends paging until Retry, so scrolling cannot repeat it.
    hasMore: () => query.hasNextPage && !query.isFetchNextPageError,
    isLoadingMore: () => query.isFetchingNextPage,
    loadMore: async () => {
      await query.fetchNextPage();
    },
    error: () => query.error ?? undefined,
    // A failed later page is the next one to read; a failed first page is
    // read from the start.
    retry: async () => {
      if (query.isFetchNextPageError) await query.fetchNextPage();
      else await query.refetch();
    },
  };
}

const COMPANY_PICKER_SEARCH_DEBOUNCE_MS = 250;

/**
 * Companies the search service matches for what a picker's field holds,
 * once typing settles: a picker that must reach beyond the companies Quick
 * Access keeps.
 */
export function useCrmCompanyPickerSearch(search: Accessor<string>) {
  const query = debouncedDependent(
    () => search().trim(),
    COMPANY_PICKER_SEARCH_DEBOUNCE_MS
  );
  // Records, not an entry point: fetch and list them only while access is
  // proven, so cached pages don't outlive a lapse in it.
  const allowed = () => crmAccessAuthority.allowed();
  const enabled = () =>
    allowed() && query().length > 0 && validateSearchServiceText(query());
  const source = useCrmCompanySearchSource(query, enabled);
  // Until typing settles, the pages answer an earlier search: list none of
  // them, and count the wait as loading.
  const settling = () => search().trim() !== query();
  return {
    companies: () => (!allowed() || settling() ? [] : source.companies()),
    isLoading: () =>
      search().trim().length > 0 &&
      (!allowed() || settling() || (enabled() && source.isLoading())),
    hasMore: source.hasMore,
    isLoadingMore: source.isLoadingMore,
    loadMore: source.loadMore,
    error: () => source.error(),
    retry: source.retry,
  };
}
