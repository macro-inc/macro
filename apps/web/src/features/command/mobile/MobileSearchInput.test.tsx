import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { MobileSearchInput } from './MobileSearchInput';
import { SearchState } from './mobileSearchState';

const navigate = vi.fn();
const flags = vi.hoisted(() => ({ typedSearch: true }));
vi.mock('../../universal-input/use-universal-input', () => ({
  useUniversalInputEnabled: () => () => false,
}));
vi.mock('./use-typed-search', () => ({
  useTypedSearch: () => () => flags.typedSearch,
}));
vi.mock('@components/app/mobile/use-mobile-nav', () => ({
  useForegroundMobileView: () => () => 'search',
  useMobileNavNavigate: () => navigate,
}));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => true }));
beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});
afterEach(() => {
  cleanup();
  flags.typedSearch = true;
  SearchState.close();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

it('keeps the same focused input through mode and Enter changes', () => {
  SearchState.open();
  render(() => <MobileSearchInput />);
  const input = screen.getByPlaceholderText('Search…');
  input.focus();
  fireEvent.input(input, { target: { value: 'teo' } });
  SearchState.searchFullText('all');
  expect(document.activeElement).toBe(input);
  expect(screen.getByPlaceholderText('Search…')).toBe(input);
  fireEvent.input(input, { target: { value: 'teo update' } });
  expect(SearchState.mode()).toBe('full-text');
  fireEvent.keyDown(input, { key: 'Enter' });
  expect(document.activeElement).toBe(input);
  expect(SearchState.isOpen()).toBe(true);
  expect(screen.queryByText('Ask AI')).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Close search' }));
  expect(SearchState.isOpen()).toBe(false);
  expect(SearchState.query()).toBe('');
  expect(navigate).toHaveBeenCalledWith('home');
});

it('offers the search tips while the field is empty', () => {
  SearchState.open();
  render(() => <MobileSearchInput />);
  fireEvent.click(screen.getByRole('button', { name: 'Search tips' }));
  expect(screen.getByText('Assigned to you')).toBeTruthy();
  expect(
    screen.getByRole('button', { name: 'All search operators' })
  ).toBeTruthy();
  fireEvent.input(screen.getByPlaceholderText('Search…'), {
    target: { value: 'launch' },
  });
  expect(screen.queryByRole('button', { name: 'Search tips' })).toBeNull();
});

it('draws the operators it reads', () => {
  SearchState.open();
  const view = render(() => <MobileSearchInput />);
  fireEvent.input(screen.getByPlaceholderText('Search…'), {
    target: { value: 'type:task launch' },
  });
  expect(
    [...view.container.querySelectorAll('[data-search-operator]')].map(
      (token) => token.textContent
    )
  ).toEqual(['type:task']);
});

it('is a plain field without typed search: no operators drawn, no tips', () => {
  flags.typedSearch = false;
  SearchState.open();
  const view = render(() => <MobileSearchInput />);
  expect(screen.queryByRole('button', { name: 'Search tips' })).toBeNull();
  fireEvent.input(screen.getByPlaceholderText('Search…'), {
    target: { value: 'type:task launch' },
  });
  expect(SearchState.query()).toBe('type:task launch');
  expect(view.container.querySelector('[data-search-operator]')).toBeNull();
});
