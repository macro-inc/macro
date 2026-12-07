import { fireAndForget } from '@core/util/fireAndForget';
import { createConnectorCatalogSearch } from '@queries/connectors';
import { ONBOARDING_FEATURED_TOOLS } from '../core/tools';

const FEATURED_SLUGS: ReadonlySet<string> = new Set(
  ONBOARDING_FEATURED_TOOLS.map((tool) => tool.slug)
);

/**
 * Stable featured apps plus one paginated, searchable catalog of the apps
 * Macro serves natively: onboarding never offers an app that would connect
 * through a hosted directory or Macro Connect.
 */
export function createOnboardingToolCatalog() {
  // Featured apps keep their own entry, so the catalog's copy of one never
  // shows beside it, on a search either.
  const catalog = createConnectorCatalogSearch(() => FEATURED_SLUGS, 'native');
  return {
    search: catalog.searchInput,
    setSearch: catalog.onSearchInput,
    entries: () => {
      const search = catalog.search().trim().toLowerCase();
      const featured = search
        ? ONBOARDING_FEATURED_TOOLS.filter((tool) =>
            tool.name.toLowerCase().includes(search)
          )
        : ONBOARDING_FEATURED_TOOLS;
      return [
        ...featured,
        ...catalog.entries().map((entry) => ({
          slug: entry.slug,
          name: entry.name,
          iconUrl: entry.iconUrl ?? null,
        })),
      ];
    },
    fetching: () => catalog.query.isFetching,
    failed: () => catalog.query.isError,
    hasMore: () => catalog.query.hasNextPage,
    loadMore: () => fireAndForget(catalog.query.fetchNextPage(), 'onboarding'),
    retry: () => fireAndForget(catalog.query.refetch(), 'onboarding'),
  };
}
