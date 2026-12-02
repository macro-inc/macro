import { SearchFiltersRow } from '@app/features/next-soup/soup-view/filters-bar/search/search-filters-row';
import { SearchRibbon } from '@app/features/next-soup/soup-view/filters-bar/search/search-ribbon';
import { SoupActiveFiltersBar } from '@app/features/next-soup/soup-view/filters-bar/soup-active-filters-bar';
import { useFilterRefinements } from '@app/features/next-soup/soup-view/filters-bar/use-filter-refinements';
import { useSoupView } from '@app/features/next-soup/soup-view/soup-view-context';
import { SplitToolbarLeft } from '@components/app/split-layout/components/SplitToolbar';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMemo, Match, Show, Switch } from 'solid-js';

/**
 * The row below a desktop soup header: the active filter chips, or Search's
 * facet row. With typed search, Search's field holds its filters as
 * operators, and its ribbon writes them there. Filter, sort, and group live
 * in the header's islands.
 */
export function SoupFiltersBar(props: { variant?: 'default' | 'tag' }) {
  const { resetToTabDefaults, consolidatedFiltersList } =
    useFilterRefinements();
  const { typedSearch } = useSoupView();

  const panel = useSplitPanelOrThrow();

  const isSearchView = createMemo(() => {
    const content = panel.handle.content();
    return content.type === 'component' && content.id === 'search';
  });

  return (
    <Show when={!isTouchDevice()}>
      <Switch>
        <Match when={isSearchView() && !typedSearch()}>
          <SplitToolbarLeft>
            <SearchFiltersRow />
          </SplitToolbarLeft>
        </Match>
        <Match when={isSearchView()}>
          <SearchRibbon />
        </Match>
        <Match when={!isSearchView() && props.variant !== 'tag'}>
          <SoupActiveFiltersBar
            filters={consolidatedFiltersList()}
            onClearAll={resetToTabDefaults}
          />
        </Match>
      </Switch>
    </Show>
  );
}
