import { createRoot } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  createCompanySearch,
  legacySearchFilter,
  refusesCompanySearch,
} from './company-search';

let dispose: (() => void) | undefined;
beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  dispose?.();
  vi.useRealTimers();
});

function setup() {
  const [state, setState] = createStore<{
    include: { crmCompanySearch?: string };
  }>({ include: {} });
  const set = vi.fn(
    (query: { include: { crmCompanySearch: string | undefined } }) =>
      setState('include', query.include)
  );
  const searchService = vi.fn();
  const search = createRoot((cleanup) => {
    dispose = cleanup;
    return createCompanySearch({
      filters: { state, set },
      searchService,
      delayMs: 250,
    });
  });
  const replaceFilter = (value: string | undefined) =>
    setState('include', { crmCompanySearch: value });
  return { search, set, searchService, replaceFilter };
}

it('narrows the CRM listing with the typed text once typing pauses', () => {
  const { search, set, searchService } = setup();
  search.set('ac');
  search.set(' acme ');
  expect(search.text()).toBe(' acme ');
  expect(set).not.toHaveBeenCalled();

  vi.advanceTimersByTime(250);
  expect(set).toHaveBeenCalledOnce();
  expect(set).toHaveBeenCalledWith({ include: { crmCompanySearch: 'acme' } });
  expect(searchService).not.toHaveBeenCalled();
});

it('clears at once, dropping a search still waiting', () => {
  const { search, set } = setup();
  search.set('acme');
  search.set('');
  expect(set).toHaveBeenCalledWith({
    include: { crmCompanySearch: undefined },
  });
  vi.advanceTimersByTime(250);
  expect(set).toHaveBeenCalledOnce();
});

it('applies a saved search without waiting', () => {
  const { search, set } = setup();
  search.restore('acme');
  expect(search.text()).toBe('acme');
  expect(set).toHaveBeenCalledWith({ include: { crmCompanySearch: 'acme' } });
});

it('shows the filter a tab change or view puts in place', () => {
  const { search, set, replaceFilter } = setup();
  search.restore('acme');
  replaceFilter(undefined);
  expect(search.text()).toBe('');

  search.set('bolt');
  replaceFilter('zenith');
  expect(search.text()).toBe('zenith');
  vi.advanceTimersByTime(250);
  expect(set).not.toHaveBeenCalledWith({
    include: { crmCompanySearch: 'bolt' },
  });
});

it('keeps the typed text while its own filter catches up', () => {
  const { search } = setup();
  search.set('acme ');
  vi.advanceTimersByTime(250);
  expect(search.text()).toBe('acme ');
});

it('moves the search to the search service when the server refuses it', () => {
  const { search, set, searchService } = setup();
  search.restore('acme');
  set.mockClear();

  search.fallBackToSearchService();
  expect(set).toHaveBeenCalledWith({
    include: { crmCompanySearch: undefined },
  });
  expect(searchService).toHaveBeenCalledWith('acme');

  search.set('acme labs');
  vi.advanceTimersByTime(250);
  expect(searchService).toHaveBeenLastCalledWith('acme labs');
  expect(set).toHaveBeenCalledOnce();

  search.fallBackToSearchService();
  expect(searchService).toHaveBeenCalledTimes(2);
});

it('moves a restored company filter to the search service after a refusal', () => {
  const { search, set, searchService, replaceFilter } = setup();
  search.fallBackToSearchService();
  set.mockClear();
  searchService.mockClear();

  replaceFilter('acme');
  expect(set).toHaveBeenCalledWith({
    include: { crmCompanySearch: undefined },
  });
  expect(searchService).toHaveBeenCalledWith('acme');
  expect(search.text()).toBe('acme');
});

it('restores an older saved search onto the search of the restored tab', () => {
  expect(legacySearchFilter('people', ' ada ')).toEqual({
    crmContactSearch: 'ada',
  });
  expect(legacySearchFilter('active', 'acme')).toEqual({
    crmCompanySearch: 'acme',
  });
  expect(legacySearchFilter('list:1', 'acme')).toEqual({
    crmCompanySearch: 'acme',
  });
  expect(legacySearchFilter('active', '  ')).toEqual({});
  expect(legacySearchFilter(undefined, undefined)).toEqual({});
});

it('recognizes only the refusal of the company search field', () => {
  expect(
    refusesCompanySearch(
      new Error(
        '[GraphQL] Invalid value for argument "input.initial.filters.crmCompanyFilter.and.right.literal", unknown field "search" of type "GraphqlCrmCompanyLiteral"'
      )
    )
  ).toBe(true);
  expect(refusesCompanySearch(new Error('[Network] Failed to fetch'))).toBe(
    false
  );
  expect(refusesCompanySearch(null)).toBe(false);
});
