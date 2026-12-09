import type { Query } from '../../next-soup/filters/filter-store';
import { useCrmWorkspace } from '../context/workspace-context';
import { createApplyCrmView } from '../primitives/apply-view';
export function useApplyCrmView() {
  const view = useCrmWorkspace();
  return createApplyCrmView({
    setActiveTab: view.setActiveTab,
    replaceFilters: (filters) =>
      view.queryFilters.replace((filters as Query | undefined) ?? null),
    replacePredicates: view.soup.predicates.set,
    setSearchText: view.setSearchText,
    setSort: (entries) => {
      view.soup.sort.setAll(
        entries as Parameters<typeof view.soup.sort.setAll>[0]
      );
      if (view.soup.sort.active().length === 0) {
        view.soup.sort.setAll(['updated_at']);
      }
    },
  });
}
