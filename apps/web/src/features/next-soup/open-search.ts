import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import type {
  ReferredFrom,
  SplitContent,
} from '@components/app/split-layout/layoutManager';
import type { SearchOperatorBinding } from './core/search-operators';
import type { Query } from './filters/filter-store';
import type { SetPredicatesInput } from './filters/filter-store/predicates-store';
import { getSearchSplit } from './soup-view/search-controllers';

/** Reuse a mounted Search view by applying its complete query and filters. */
export function createGlobalSearchOpener(referredFrom: ReferredFrom) {
  const { openWithSplit } = useSplitLayout();
  return (
    search: {
      query: string;
      /** What the opener's tokens in `query` stand for, by id. */
      bindings?: SearchOperatorBinding[];
      filters: Query;
      clientFilters: SetPredicatesInput<string>;
    },
    newSplit = false
  ) => {
    const manager = globalSplitManager();
    const active = manager?.activeSplit();
    const content = active?.content();
    const activeShowsSearch =
      content?.type === 'component' && content.id === 'search';
    if (!newSplit && activeShowsSearch && active) {
      const controller = getSearchSplit(active.id);
      if (controller) {
        controller.applyOverrides(search);
        active.activate();
        return;
      }
    }
    const searchContent: SplitContent = {
      type: 'component',
      id: 'search',
      preserveParams: true,
      params: {
        initialQuery: search.query,
        initialBindings: search.bindings,
        initialFilters: search.filters,
        initialClientFilters: search.clientFilters,
      },
    };
    const result = openWithSplit(searchContent, {
      referredFrom,
      preferNewSplit: newSplit,
      // A Search open in another split takes the search. Only a new split
      // that fits, or the active Search before its view registers, gets an
      // entry of its own: the router hands any other visit to the open one.
      allowDuplicate:
        activeShowsSearch || (newSplit && (manager?.canAppendSplit() ?? true)),
    });
    if (result.status !== 'reused' || !result.split) return;
    const controller = getSearchSplit(result.split.id);
    if (controller) {
      controller.applyOverrides(search);
      return;
    }
    result.split.replace({ next: searchContent, referredFrom });
  };
}
