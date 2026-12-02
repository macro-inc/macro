import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, For, type JSX } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { SearchFacetChip } from './search-facet-chip';
import type { SearchFacetVM } from './search-facets';

// jsdom has no viewport measurements. Keep the real Kobalte options and events.
vi.mock('virtua/solid', () => ({
  Virtualizer: (props: {
    data: unknown[];
    children: (item: unknown) => JSX.Element;
  }) => <For each={props.data}>{props.children}</For>,
}));

let motionStyles: HTMLStyleElement;
beforeEach(() => {
  motionStyles = document.createElement('style');
  motionStyles.textContent =
    '* { transition-duration: 0s; animation-name: none; }';
  document.head.append(motionStyles);
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  vi.stubGlobal('scrollTo', vi.fn());
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  cleanup();
  motionStyles.remove();
  vi.unstubAllGlobals();
});

const tags = () =>
  ({
    id: 'tags',
    label: 'Tags',
    kind: 'multi',
    values: () => [{ id: 'any', label: 'Any' }],
    isDefault: () => true,
    reset: vi.fn(),
    options: () => [
      { id: 'a', label: 'alpha' },
      { id: 'b', label: 'beta' },
    ],
    activeIds: () => [],
    onChange: vi.fn(),
    placeholder: 'Search tags',
  }) satisfies SearchFacetVM;

it.each([
  ['Enter', 'Enter'],
  ['Space', ' '],
])(
  'opens a multi chip from the keyboard with %s, in the tab order, and gives focus back on close',
  async (_, key) => {
    render(() => <SearchFacetChip facet={tags()} />);
    const trigger = screen.getByRole('button', { name: 'Change Tags filter' });
    expect(trigger.tabIndex).toBe(0);
    trigger.focus();

    fireEvent.keyDown(trigger, { key });

    const search = await screen.findByPlaceholderText('Search tags');
    await waitFor(() => expect(document.activeElement).toBe(search));
    expect(screen.getByRole('listbox')).toBeTruthy();

    fireEvent.keyDown(search, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('listbox')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(trigger));
  }
);

it('keeps the hidden combobox input out of the Tab order, beside its chip', () => {
  render(() => <SearchFacetChip facet={tags()} />);
  const chip = screen.getByRole('group', { name: 'Tags' });
  const inputs = [...chip.querySelectorAll('input')];
  expect(inputs.length).toBeGreaterThan(0);
  for (const input of inputs) expect(input.tabIndex).toBe(-1);
});

it.each([
  ['the keyboard', 0, false, true],
  ['the keyboard', 0, true, true],
  ['the pointer', 1, false, false],
])(
  'after a clear from %s (click detail %i, chip rebuilt %s), focus on the chip is %s',
  async (_, detail, rebuilt, onChip) => {
    // The row lists each facet; clearing Type hands it new facet objects,
    // which rebuilds their chips.
    const cleared = { ...tags(), isDefault: () => true };
    const [isDefault, setDefault] = createSignal(false);
    const [facets, setFacets] = createSignal<SearchFacetVM[]>([]);
    setFacets([
      {
        ...tags(),
        isDefault,
        reset: () => (rebuilt ? setFacets([cleared]) : setDefault(true)),
      },
    ]);
    render(() => (
      <div aria-label="Search filters">
        <For each={facets()}>
          {(facet) => <SearchFacetChip facet={facet} />}
        </For>
      </div>
    ));
    const clear = screen.getByRole('button', { name: 'Clear Tags filter' });
    clear.focus();

    fireEvent.click(clear, { detail });

    expect(
      screen.queryByRole('button', { name: 'Clear Tags filter' })
    ).toBeNull();
    await Promise.resolve();
    const value = screen.getByRole('button', { name: 'Change Tags filter' });
    expect(document.activeElement === value).toBe(onChip);
  }
);

it('after clearing Type from the keyboard, which rebuilds the row, focus is on Type', async () => {
  const type = (isDefault: boolean, reset: () => void) =>
    ({
      id: 'type',
      label: 'Type',
      kind: 'single',
      values: () => [{ id: 'task', label: 'Tasks' }],
      isDefault: () => isDefault,
      reset,
      options: [
        { id: 'all', label: 'All' },
        { id: 'task', label: 'Tasks' },
      ],
      selectedId: () => (isDefault ? 'all' : 'task'),
      onSelect: vi.fn(),
    }) satisfies SearchFacetVM;
  const [facets, setFacets] = createSignal<SearchFacetVM[]>([]);
  setFacets([type(false, () => setFacets([type(true, vi.fn()), tags()]))]);
  render(() => (
    <div aria-label="Search filters">
      <For each={facets()}>{(facet) => <SearchFacetChip facet={facet} />}</For>
    </div>
  ));
  const clear = screen.getByRole('button', { name: 'Clear Type filter' });
  clear.focus();

  fireEvent.click(clear, { detail: 0 });

  await Promise.resolve();
  const chip = screen.getByRole('group', { name: 'Type' });
  expect(chip.contains(document.activeElement)).toBe(true);
  expect(document.activeElement?.getAttribute('aria-haspopup')).toBeTruthy();
});

it('after picking a type from the keyboard, which rebuilds the row, focus is on Type', async () => {
  const type = (selected: string) =>
    ({
      id: 'type',
      label: 'Type',
      kind: 'single',
      values: () => [{ id: selected, label: selected }],
      isDefault: () => selected === 'all',
      reset: vi.fn(),
      options: [
        { id: 'all', label: 'All' },
        { id: 'task', label: 'Tasks' },
      ],
      selectedId: () => selected,
      onSelect: (id: string) => setFacets([type(id)]),
    }) satisfies SearchFacetVM;
  const [facets, setFacets] = createSignal<SearchFacetVM[]>([type('all')]);
  render(() => (
    <div aria-label="Search filters">
      <For each={facets()}>{(facet) => <SearchFacetChip facet={facet} />}</For>
    </div>
  ));
  const trigger = screen.getByRole('button', { name: 'all' });
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'Enter' });
  const tasks = await screen.findByRole('menuitem', { name: 'Tasks' });

  tasks.focus();
  fireEvent.keyDown(tasks, { key: 'Enter' });

  await waitFor(() =>
    expect(screen.getByRole('group', { name: 'Type' })).not.toBeNull()
  );
  await waitFor(() => expect(document.activeElement?.textContent).toBe('task'));
  expect(
    screen.getByRole('group', { name: 'Type' }).contains(document.activeElement)
  ).toBe(true);
});
