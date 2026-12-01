import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createCompanySearch } from './company-search';

let dispose: (() => void) | undefined;
beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  dispose?.();
  vi.useRealTimers();
});

function setup() {
  const set = vi.fn();
  const search = createRoot((cleanup) => {
    dispose = cleanup;
    return createCompanySearch({ set }, 250);
  });
  return { search, set };
}

it('narrows the CRM listing with the typed text once typing pauses', () => {
  const { search, set } = setup();
  search.set('ac');
  search.set(' acme ');
  expect(search.text()).toBe(' acme ');
  expect(set).not.toHaveBeenCalled();

  vi.advanceTimersByTime(250);
  expect(set).toHaveBeenCalledOnce();
  expect(set).toHaveBeenCalledWith({ include: { crmCompanySearch: 'acme' } });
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
