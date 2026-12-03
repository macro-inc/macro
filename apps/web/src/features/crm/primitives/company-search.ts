import { debounce } from '@core/util/debounce';
import { createEffect, createSignal, on, onCleanup, untrack } from 'solid-js';

type CompanySearchFilters = {
  state: { include: { crmCompanySearch?: string } };
  set(query: { include: { crmCompanySearch: string | undefined } }): void;
};

type CompanySearchOptions = {
  filters: CompanySearchFilters;
  /** The Soup view's own search, which queries the search service. */
  searchService: (value: string) => void;
  delayMs?: number;
};

/**
 * The Companies search box. Its text narrows the CRM company listing through
 * the `crmCompanySearch` filter, as People's search does through
 * `crmContactSearch`, so a search keeps the list's sort and paging; the
 * search service would return results in its own order. Typing waits a
 * moment before the list reloads; clearing applies at once. The filter is
 * the source of truth: when a tab change or a view replaces it, the box shows
 * the new value and drops a search still waiting.
 */
export function createCompanySearch({
  filters,
  searchService,
  delayMs = 250,
}: CompanySearchOptions) {
  const [text, setText] = createSignal('');
  let viaService = false;
  const apply = (value: string) =>
    filters.set({ include: { crmCompanySearch: value.trim() || undefined } });
  const applyLater = debounce(apply, delayMs);
  onCleanup(applyLater.clear);
  createEffect(
    on(
      () => filters.state.include.crmCompanySearch,
      (value) => {
        if (viaService) {
          // A view or tab restore must not send the field the server refused.
          if (!value) return;
          apply('');
          setText(value);
          searchService(value);
          return;
        }
        if ((value ?? '') === untrack(text).trim()) return;
        applyLater.clear();
        setText(value ?? '');
      },
      { defer: true }
    )
  );
  return {
    text,
    set(value: string) {
      setText(value);
      if (viaService) {
        searchService(value);
        return;
      }
      if (value.trim()) {
        applyLater(value);
        return;
      }
      applyLater.clear();
      apply('');
    },
    /** A saved or restored search, shown and applied without the delay. */
    restore(value: string) {
      applyLater.clear();
      setText(value);
      if (viaService) searchService(value);
      else apply(value);
    },
    /**
     * The server predates the listing's search and refused the filter, as
     * while a release's web app is live before its backend: search through
     * the search service, as before, until the workspace remounts.
     */
    fallBackToSearchService() {
      if (viaService) return;
      viaService = true;
      applyLater.clear();
      apply('');
      searchService(text());
    },
  };
}

/** True when a server without the company listing's search refused it. */
export function refusesCompanySearch(error: Error | null | undefined) {
  return (
    error?.message.includes(
      'unknown field "search" of type "GraphqlCrmCompanyLiteral"'
    ) ?? false
  );
}

/**
 * Views and entries saved before Companies and People searched their own
 * listings keep their text in `searchText`; it becomes the restored tab's
 * own search filter.
 */
export function legacySearchFilter(
  tab: string | undefined,
  searchText: string | undefined
): { crmCompanySearch?: string; crmContactSearch?: string } {
  const value = searchText?.trim();
  if (!value) return {};
  return tab === 'people'
    ? { crmContactSearch: value }
    : { crmCompanySearch: value };
}
