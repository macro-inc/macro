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
  // jsdom has no PointerEvent; Kobalte reads a press's pointerType and button.
  if (typeof window.PointerEvent === 'undefined')
    vi.stubGlobal(
      'PointerEvent',
      class extends MouseEvent {
        pointerType: string;
        constructor(type: string, init: PointerEventInit = {}) {
          super(type, init);
          this.pointerType = init.pointerType ?? '';
        }
      }
    );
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

it('opens a multi chip from a click with no pointer press first, as assistive tech sends', async () => {
  render(() => <SearchFacetChip facet={tags()} />);
  const trigger = screen.getByRole('button', { name: 'Change Tags filter' });
  trigger.focus();

  fireEvent.click(trigger, { detail: 0 });

  const search = await screen.findByPlaceholderText('Search tags');
  await waitFor(() => expect(document.activeElement).toBe(search));
  expect(screen.getByRole('listbox')).toBeTruthy();

  fireEvent.keyDown(search, { key: 'Escape' });
  await waitFor(() => expect(screen.queryByRole('listbox')).toBeNull());
  await waitFor(() => expect(document.activeElement).toBe(trigger));
});

it.each(['mouse', 'touch'])(
  'opens a multi chip once from a %s press and its click, not toggling it shut',
  async (pointerType) => {
    render(() => <SearchFacetChip facet={tags()} />);
    const trigger = screen.getByRole('button', { name: 'Change Tags filter' });

    fireEvent.pointerDown(trigger, { pointerType, button: 0 });
    fireEvent.pointerUp(trigger, { pointerType, button: 0 });
    fireEvent.click(trigger, { detail: 1 });

    expect(await screen.findByRole('listbox')).toBeTruthy();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.queryByRole('listbox')).not.toBeNull();

    // A pointer open keeps the pointer's focus on close, not the chip's.
    fireEvent.keyDown(screen.getByPlaceholderText('Search tags'), {
      key: 'Escape',
    });
    await waitFor(() => expect(screen.queryByRole('listbox')).toBeNull());
    await Promise.resolve();
    expect(document.activeElement).not.toBe(trigger);
  }
);

it('opens from a bare click after an earlier touch tap, which Kobalte remembers', async () => {
  render(() => <SearchFacetChip facet={tags()} />);
  const trigger = screen.getByRole('button', { name: 'Change Tags filter' });
  fireEvent.pointerDown(trigger, { pointerType: 'touch', button: 0 });
  fireEvent.click(trigger, { detail: 1 });
  fireEvent.keyDown(await screen.findByPlaceholderText('Search tags'), {
    key: 'Escape',
  });
  await waitFor(() => expect(screen.queryByRole('listbox')).toBeNull());

  fireEvent.click(trigger, { detail: 0 });

  expect(await screen.findByRole('listbox')).toBeTruthy();
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(screen.queryByRole('listbox')).not.toBeNull();
});

it('opens from a bare click after a press that never became a click', async () => {
  render(() => <SearchFacetChip facet={tags()} />);
  const trigger = screen.getByRole('button', { name: 'Change Tags filter' });
  fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 2 });

  fireEvent.click(trigger, { detail: 0 });

  expect(await screen.findByRole('listbox')).toBeTruthy();
});

it('keeps an open picker open on a bare click after an earlier touch tap', async () => {
  render(() => <SearchFacetChip facet={tags()} />);
  const trigger = screen.getByRole('button', { name: 'Change Tags filter' });
  fireEvent.pointerDown(trigger, { pointerType: 'touch', button: 0 });
  fireEvent.click(trigger, { detail: 1 });
  expect(await screen.findByRole('listbox')).toBeTruthy();

  fireEvent.click(trigger, { detail: 0 });

  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(screen.queryByRole('listbox')).not.toBeNull();
});

it('leaves a picker the mouse opened to the mouse on a bare click, closing to the pane', async () => {
  render(() => <SearchFacetChip facet={tags()} />);
  const trigger = screen.getByRole('button', { name: 'Change Tags filter' });
  fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 });
  fireEvent.click(trigger, { detail: 1 });
  const search = await screen.findByPlaceholderText('Search tags');

  fireEvent.click(trigger, { detail: 0 });
  fireEvent.keyDown(search, { key: 'Escape' });

  await waitFor(() => expect(screen.queryByRole('listbox')).toBeNull());
  await Promise.resolve();
  expect(document.activeElement).not.toBe(trigger);
});

it('tints every chip button on keyboard focus with its hover tint', () => {
  const type = {
    id: 'type',
    label: 'Type',
    kind: 'single',
    values: () => [{ id: 'task', label: 'Tasks' }],
    isDefault: () => false,
    reset: vi.fn(),
    options: [{ id: 'task', label: 'Tasks' }],
    selectedId: () => 'task',
    onSelect: vi.fn(),
  } satisfies SearchFacetVM;
  const tagged = {
    ...tags(),
    isDefault: () => false,
    mode: {
      value: () => 'any' as const,
      onSelect: vi.fn(),
      visible: () => true,
    },
  } satisfies SearchFacetVM;
  render(() => (
    <>
      <SearchFacetChip facet={type} />
      <SearchFacetChip facet={tagged} />
    </>
  ));
  const buttons = ['Type', 'Tags'].flatMap((name) => [
    ...screen.getByRole('group', { name }).querySelectorAll('button'),
  ]);
  // Type's value and clear; Tags' mode, value and clear.
  expect(buttons).toHaveLength(5);
  for (const button of buttons)
    expect(button.classList, button.outerHTML.slice(0, 80)).toContain(
      'keyboard:not-data-disabled:focus-visible:bg-button-tertiary-hover'
    );
});
