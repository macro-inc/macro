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
// The names the field reads whole across words: one tag, loaded.
vi.mock(
  '@app/features/next-soup/soup-view/filters-bar/tag-filter-state',
  () => ({
    createTagOptions: () => ({
      options: () => [],
      defByOption: () => new Map(),
    }),
  })
);
vi.mock('@app/features/next-soup/soup-view/search-operator-lookup', () => ({
  createSearchOperatorLookup: () => () => ({
    userId: 'macro|me@example.com',
    tags: (name: string) =>
      name.toLowerCase() === 'team offsite'
        ? [{ propertyId: 'tags', optionId: 'offsite' }]
        : [],
    inboxes: () => [],
    channels: () => [],
  }),
}));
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

it('keeps the same focused input through mode changes', () => {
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
  expect(screen.queryByText('Ask AI')).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Close search' }));
  expect(SearchState.isOpen()).toBe(false);
  expect(SearchState.query()).toBe('');
  expect(navigate).toHaveBeenCalledWith('home');
});

it('runs the full-text search on the keyboard Search key and drops the keyboard', () => {
  SearchState.open();
  render(() => <MobileSearchInput />);
  const input = screen.getByPlaceholderText('Search…');
  expect(input.getAttribute('enterkeyhint')).toBe('search');
  input.focus();
  fireEvent.input(input, { target: { value: 'birds' } });
  expect(
    fireEvent(
      input,
      new InputEvent('beforeinput', {
        inputType: 'insertLineBreak',
        isComposing: true,
        bubbles: true,
        cancelable: true,
      })
    )
  ).toBe(true);
  expect(SearchState.mode()).toBe('name');
  expect(document.activeElement).toBe(input);
  expect(
    fireEvent(
      input,
      new InputEvent('beforeinput', {
        inputType: 'insertLineBreak',
        bubbles: true,
        cancelable: true,
      })
    )
  ).toBe(false);
  expect(SearchState.mode()).toBe('full-text');
  expect(SearchState.query()).toBe('birds');
  expect(document.activeElement).not.toBe(input);
  expect(SearchState.isOpen()).toBe(true);
});

it('ends an operator still being typed so the Search key shows its results', () => {
  SearchState.open();
  render(() => <MobileSearchInput />);
  const input = screen.getByPlaceholderText('Search…');
  input.focus();
  fireEvent.input(input, { target: { value: 'launch after:' } });
  expect(
    fireEvent(
      input,
      new InputEvent('beforeinput', {
        inputType: 'insertParagraph',
        bubbles: true,
        cancelable: true,
      })
    )
  ).toBe(false);
  expect(SearchState.query()).toBe('launch after: ');
  expect(SearchState.mode()).toBe('full-text');
});

it('keeps Projects to names on the Search key', () => {
  flags.typedSearch = false;
  SearchState.open();
  SearchState.session().setCategory('projects');
  render(() => <MobileSearchInput />);
  const input = screen.getByPlaceholderText('Search…');
  input.focus();
  fireEvent.input(input, { target: { value: 'launch' } });
  fireEvent(
    input,
    new InputEvent('beforeinput', {
      inputType: 'insertLineBreak',
      bubbles: true,
      cancelable: true,
    })
  );
  expect(SearchState.mode()).toBe('name');
  expect(document.activeElement).not.toBe(input);
});

it('leaves the text as typed when the field reads no operators', () => {
  flags.typedSearch = false;
  SearchState.open();
  render(() => <MobileSearchInput />);
  const input = screen.getByPlaceholderText('Search…');
  input.focus();
  fireEvent.input(input, { target: { value: 'launch after:' } });
  expect(
    fireEvent(
      input,
      new InputEvent('beforeinput', {
        inputType: 'insertLineBreak',
        bubbles: true,
        cancelable: true,
      })
    )
  ).toBe(false);
  expect(SearchState.query()).toBe('launch after:');
  expect(SearchState.mode()).toBe('full-text');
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

it('draws a tag named across words whole once the field knows it', () => {
  SearchState.open();
  const view = render(() => <MobileSearchInput />);
  fireEvent.input(screen.getByPlaceholderText('Search…'), {
    target: { value: 'tag:team offsite launch' },
  });
  expect(
    [...view.container.querySelectorAll('[data-search-operator]')].map(
      (token) => token.textContent
    )
  ).toEqual(['tag:team offsite']);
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
