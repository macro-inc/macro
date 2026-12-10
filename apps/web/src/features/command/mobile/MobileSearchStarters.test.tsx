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
import { SEARCH_DATE_SPANS } from './search-starters';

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

it('walks the rows from the field with a keyboard, ArrowUp first to the last row', () => {
  createRoot((dispose) => {
    const { query, setQuery, suggestions } = suggest('launch tag:');
    const key = (key: string, init: KeyboardEventInit = {}) =>
      suggestions.takeKey(new KeyboardEvent('keydown', { key, ...init }));
    const count = suggestions.rows().length;
    expect(count).toBeGreaterThan(0);
    expect(suggestions.active()).toBe(-1);
    // With none highlighted, Enter is the field's: it runs the search.
    expect(key('Enter')).toBe(false);

    expect(key('ArrowUp')).toBe(true);
    expect(suggestions.active()).toBe(count - 1);
    expect(key('ArrowUp', { shiftKey: true })).toBe(false);
    expect(key('Enter', { shiftKey: true })).toBe(false);
    expect(suggestions.active()).toBe(count - 1);

    for (let step = 0; step < count; step++) key('ArrowUp');
    expect(suggestions.active()).toBe(-1);
    expect(key('ArrowDown')).toBe(true);
    expect(suggestions.active()).toBe(0);

    // An edit starts the rows over with none highlighted.
    setQuery('launch tag:Q');
    expect(suggestions.active()).toBe(-1);
    // Even one that brings the same text back.
    key('ArrowUp');
    setQuery('launch tag:Qx');
    setQuery('launch tag:Q');
    expect(suggestions.active()).toBe(-1);
    key('ArrowUp');
    suggestions.clearHighlight();
    expect(suggestions.active()).toBe(-1);
    // A composing input method's keys are its own.
    expect(key('ArrowUp', { isComposing: true })).toBe(false);
    key('ArrowUp');
    expect(key('Enter')).toBe(true);
    expect(query()).toBe('launch tag:"Q3 launch" ');
    expect(key('ArrowUp')).toBe(false);
    dispose();
  });
});

it('walks a date operator spans after its rows and Tab takes the highlighted one', () => {
  createRoot((dispose) => {
    const { query, suggestions } = suggest('launch newer_than:');
    const key = (key: string) =>
      suggestions.takeKey(new KeyboardEvent('keydown', { key }));
    expect(key('ArrowUp')).toBe(true);
    expect(suggestions.active()).toBe(
      suggestions.rows().length + SEARCH_DATE_SPANS.length - 1
    );
    expect(key('Tab')).toBe(true);
    expect(query()).toBe('launch newer_than:1y ');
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

it('keeps its pills across keystrokes, changing only what they read', () => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  const [query, setQuery] = createSignal('bud');
  render(() => <MobileSearchStarters query={query} setQuery={setQuery} />);
  const pills = () => screen.getAllByRole('button');
  // The same nodes, not equal-looking new ones.
  const expectSamePills = (expected: HTMLElement[]) => {
    const shown = pills();
    expect(shown).toHaveLength(expected.length);
    shown.forEach((pill, index) => expect(pill).toBe(expected[index]));
  };
  const before = pills();
  expect(before.map((pill) => pill.textContent)).toEqual([
    'From',
    'Type',
    'Tag',
    'Date',
    'Unread',
  ]);

  setQuery('budget');
  expectSamePills(before);

  setQuery('budget from:me');
  expectSamePills(before);
  expect(before[0].textContent).toBe('You');

  // From, Date and Unread leave beside `type:task`; Type and Tag stay.
  setQuery('budget type:task');
  expectSamePills([before[1], before[2]]);
  expect(before[1].textContent).toBe('Tasks');

  // The ones that come back read as before, beside the pills that stayed.
  setQuery('budget');
  const after = pills();
  expect(after.map((pill) => pill.textContent)).toEqual([
    'From',
    'Type',
    'Tag',
    'Date',
    'Unread',
  ]);
  expect(after[1]).toBe(before[1]);
  expect(after[2]).toBe(before[2]);
});
