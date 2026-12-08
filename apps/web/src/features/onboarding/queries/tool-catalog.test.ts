import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ONBOARDING_FEATURED_TOOLS } from '../core/tools';
import { orderOnboardingTools } from '../primitives/tools';
import { createOnboardingToolCatalog } from './tool-catalog';

const mocks = vi.hoisted(() => ({ catalog: vi.fn(), query: vi.fn() }));
vi.mock('@queries/connectors', () => ({
  createConnectorCatalogSearch: mocks.catalog,
  useConnectorCatalogQuery: mocks.query,
}));

const entry = (slug: string, name = slug) => ({
  key: `app/${slug}`,
  slug,
  name,
  iconUrl: `https://example.com/${slug}.png`,
  categories: [],
});

afterEach(() => vi.clearAllMocks());

describe('onboarding directory adapter', () => {
  it('shows stable featured apps without extra requests and keeps live native search and pagination', () => {
    createRoot((dispose) => {
      const [search, setSearch] = createSignal('');
      const [page, setPage] = createSignal([entry('mysql'), entry('stripe')]);
      const fetchNextPage = vi.fn();
      mocks.catalog.mockImplementation(
        (exclude: () => ReadonlySet<string>) => ({
          search,
          searchInput: search,
          onSearchInput: setSearch,
          entries: () => page().filter((app) => !exclude().has(app.slug)),
          query: {
            isFetching: false,
            isError: false,
            hasNextPage: true,
            fetchNextPage,
          },
        })
      );
      const catalog = createOnboardingToolCatalog();
      expect(
        orderOnboardingTools(catalog.entries()).map((tool) => tool.slug)
      ).toEqual([
        ...ONBOARDING_FEATURED_TOOLS.map(({ slug }) => slug),
        'mysql',
      ]);
      expect(
        catalog.entries().find((tool) => tool.slug === 'linear')?.iconUrl
      ).toBe('https://linear.app/static/apple-touch-icon.png?v=2');
      expect(mocks.catalog.mock.calls[0]?.[1]).toBe('native');
      catalog.loadMore();
      expect(fetchNextPage).toHaveBeenCalledOnce();
      expect(catalog.hasMore()).toBe(true);
      setPage([
        ...page(),
        entry('posthog'),
        entry('sentry'),
        entry('google_drive'),
        entry('google_sheets'),
      ]);
      expect(
        orderOnboardingTools(catalog.entries()).map((tool) => tool.slug)
      ).toEqual([
        ...ONBOARDING_FEATURED_TOOLS.map(({ slug }) => slug),
        'mysql',
        'google_drive',
        'google_sheets',
      ]);
      catalog.setSearch('obscure');
      setPage([entry('obscure_app')]);
      expect(catalog.entries().map((tool) => tool.slug)).toEqual([
        'obscure_app',
      ]);
      expect(mocks.query).not.toHaveBeenCalled();
      expect(mocks.catalog).toHaveBeenCalledOnce();
      catalog.setSearch('airtable_oauth');
      setPage([entry('airtable_oauth', 'Airtable')]);
      expect(catalog.entries().map((tool) => tool.slug)).toEqual([
        'airtable_oauth',
      ]);
      catalog.setSearch('github');
      setPage([entry('github', 'Directory GitHub')]);
      expect(catalog.entries()).toEqual([
        { slug: 'github', name: 'GitHub', iconUrl: null },
      ]);
      expect(
        mocks.query.mock.calls.some((call) => call[0]() === 'GitHub')
      ).toBe(false);
      dispose();
    });
  });
});
