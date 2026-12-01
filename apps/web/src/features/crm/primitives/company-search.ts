import { debounce } from '@core/util/debounce';
import { createSignal, onCleanup } from 'solid-js';

type CompanySearchFilters = {
  set(query: { include: { crmCompanySearch: string | undefined } }): void;
};

/**
 * The Companies search box. Its text narrows the CRM company listing through
 * the `crmCompanySearch` filter, as People's search does through
 * `crmContactSearch`, so a search keeps the list's sort and paging; the
 * search service would return results in its own order. Typing waits a
 * moment before the list reloads; clearing applies at once.
 */
export function createCompanySearch(
  filters: CompanySearchFilters,
  delayMs = 250
) {
  const [text, setText] = createSignal('');
  const apply = (value: string) =>
    filters.set({ include: { crmCompanySearch: value.trim() || undefined } });
  const applyLater = debounce(apply, delayMs);
  onCleanup(applyLater.clear);
  return {
    text,
    set(value: string) {
      setText(value);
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
      apply(value);
    },
  };
}
