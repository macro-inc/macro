import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createCompanySearch, refusesCompanySearch } from './company-search';

let dispose: (() => void) | undefined;
beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  dispose?.();
  vi.useRealTimers();
});

function setup() {
  const set = vi.fn();
  const searchService = vi.fn();
  const search = createRoot((cleanup) => {
    dispose = cleanup;
    return createCompanySearch({
      filters: { set },
      searchService,
      delayMs: 250,
    });
  });
  return { search, set, searchService };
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
