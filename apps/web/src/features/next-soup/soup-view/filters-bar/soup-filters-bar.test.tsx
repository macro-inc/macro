import { cleanup, render, screen } from '@solidjs/testing-library';
import type { ParentProps } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { SoupFiltersBar } from './soup-filters-bar';

const mocks = vi.hoisted(() => ({ view: 'search', typedSearch: true }));
vi.mock(
  '@app/features/next-soup/soup-view/filters-bar/search/search-filters-row',
  () => ({ SearchFiltersRow: () => <div>Search filter row</div> })
);
vi.mock(
  '@app/features/next-soup/soup-view/filters-bar/search/search-ribbon',
  () => ({ SearchRibbon: () => <div>Search ribbon</div> })
);
vi.mock(
  '@app/features/next-soup/soup-view/filters-bar/soup-active-filters-bar',
  () => ({ SoupActiveFiltersBar: () => <div>Active filters</div> })
);
vi.mock(
  '@app/features/next-soup/soup-view/filters-bar/use-filter-refinements',
  () => ({
    useFilterRefinements: () => ({
      resetToTabDefaults: vi.fn(),
      consolidatedFiltersList: () => [],
    }),
  })
);
vi.mock('@app/features/next-soup/soup-view/soup-view-context', () => ({
  useSoupView: () => ({ typedSearch: () => mocks.typedSearch }),
}));
vi.mock('@components/app/split-layout/components/SplitToolbar', () => ({
  SplitToolbarLeft: (props: ParentProps) => <>{props.children}</>,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    handle: { content: () => ({ type: 'component', id: mocks.view }) },
  }),
}));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));

afterEach(() => {
  cleanup();
  mocks.view = 'search';
  mocks.typedSearch = true;
});

it('shows Search its filter row without typed search', () => {
  mocks.typedSearch = false;
  render(() => <SoupFiltersBar />);
  expect(screen.getByText('Search filter row')).toBeTruthy();
  expect(screen.queryByText('Search ribbon')).toBeNull();
  expect(screen.queryByText('Active filters')).toBeNull();
});

it('shows Search its ribbon with typed search, which writes to its field', () => {
  render(() => <SoupFiltersBar />);
  expect(screen.getByText('Search ribbon')).toBeTruthy();
  expect(screen.queryByText('Search filter row')).toBeNull();
  expect(screen.queryByText('Active filters')).toBeNull();
});

it('shows other views their active filters either way', () => {
  mocks.view = 'home';
  for (const typedSearch of [true, false]) {
    mocks.typedSearch = typedSearch;
    render(() => <SoupFiltersBar />);
    expect(screen.getByText('Active filters')).toBeTruthy();
    expect(screen.queryByText('Search filter row')).toBeNull();
    expect(screen.queryByText('Search ribbon')).toBeNull();
    cleanup();
  }
});
