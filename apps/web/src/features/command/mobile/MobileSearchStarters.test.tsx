import { fireEvent, render, screen } from '@solidjs/testing-library';
import { createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';

vi.mock(
  '@app/features/next-soup/soup-view/filters-bar/search-operator-values',
  () => ({
    createSearchOperatorValues: () => () => ({
      people: [],
      tags: ['Q3 launch'],
      inboxes: [],
      ownInboxes: [],
      channels: [],
    }),
  })
);

import {
  createMobileSearchSuggestions,
  MobileSearchStarters,
} from './MobileSearchStarters';

const suggest = (initial: string) => {
  const [query, setQuery] = createSignal(initial);
  const suggestions = createMobileSearchSuggestions(query, setQuery);
  return { query, setQuery, suggestions };
};

it('writes a picked row in place of what is typed, then a space', () => {
  createRoot((dispose) => {
    const { query, setQuery, suggestions } = suggest('launch type:ta');
    expect(suggestions.showing()).toBe(true);
    suggestions.pickRow(0);
    expect(query()).toBe('launch type:task ');
    expect(suggestions.showing()).toBe(false);

    setQuery('launch tag:q');
    suggestions.pickRow(0);
    expect(query()).toBe('launch tag:"Q3 launch" ');

    // A word that starts an operator's name offers nothing.
    setQuery('launch status');
    expect(suggestions.showing()).toBe(false);
    dispose();
  });
});

it('offers spans and a picked date for a date operator', () => {
  createRoot((dispose) => {
    const { query, setQuery, suggestions } = suggest('launch newer_than:');
    expect(suggestions.typesDate()).toBe(true);
    suggestions.pickSpan('7d');
    expect(query()).toBe('launch newer_than:7d ');

    setQuery('launch newer_than:');
    suggestions.pickDate('2026-06-01');
    expect(query()).toBe('launch after:2026/06/01 ');

    // A whole date operator at the end offers nothing more.
    setQuery('launch newer_than:7d');
    expect(suggestions.typesDate()).toBe(false);
    dispose();
  });
});

it('names both ORed types on the Type pill and keeps them when it is tapped', () => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  const [query, setQuery] = createSignal('budget type:task OR type:meeting');
  render(() => <MobileSearchStarters query={query} setQuery={setQuery} />);
  const pill = screen.getByRole('button', { name: 'Tasks or Calendar' });
  fireEvent.click(pill);
  expect(query()).toBe('budget type:task OR type:meeting type:');
});

it('names both ORed senders on the From pill and keeps them when it is tapped', () => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  const [query, setQuery] = createSignal(
    'from:me OR from:pat@example.com budget'
  );
  render(() => <MobileSearchStarters query={query} setQuery={setQuery} />);
  fireEvent.click(
    screen.getByRole('button', { name: 'You or pat@example.com' })
  );
  expect(query()).toBe('budget from:me OR from:pat@example.com OR from:');
});
