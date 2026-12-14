import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ListControlOption } from './ListDropdowns';
import type { ListViewColumnItem } from './ListViewMenu';

let coarsePointer = false;
Object.defineProperty(window, 'matchMedia', {
  writable: true,
  configurable: true,
  value: (query: string): MediaQueryList => ({
    get matches() {
      return query === '(pointer: coarse)' && coarsePointer;
    },
    media: query,
    onchange: null,
    addListener: () => {},
    removeListener: () => {},
    addEventListener: () => {},
    removeEventListener: () => {},
    dispatchEvent: () => false,
  }),
});

// Imported after matchMedia is installed: isTouchDevice reads it at load.
const { ListViewMenu, SelectionRow } = await import('./ListViewMenu');

/** isTouchDevice reads the pointer again on a resize. */
function setTouchDevice(touch: boolean) {
  coarsePointer = touch;
  window.dispatchEvent(new Event('resize'));
}

type Layout = 'list' | 'board';
type Group = 'none' | 'status';
type Sort = 'updated' | 'created' | 'relevance';

const LAYOUTS: ListControlOption<Layout>[] = [
  { id: 'list', label: 'List' },
  { id: 'board', label: 'Board' },
];
const GROUPS: ListControlOption<Group>[] = [
  { id: 'none', label: 'None' },
  { id: 'status', label: 'Status' },
];
const SORTS: ListControlOption<Sort>[] = [
  { id: 'updated', label: 'Updated' },
  { id: 'created', label: 'Created' },
];

// In the list's own order, shown and hidden mixed.
const COLUMNS: ListViewColumnItem<string>[] = [
  { id: 'status', label: 'Status', shown: true },
  { id: 'priority', label: 'Priority', shown: false },
  { id: 'assignee', label: 'Assignee', shown: true },
  { id: 'due', label: 'Due date', shown: false },
];

beforeEach(() => {
  // jsdom has none of these. Kobalte's listbox scrolls its focused option
  // into view, and the touch sheet measures itself.
  vi.stubGlobal('scrollTo', vi.fn());
  Element.prototype.scrollIntoView = vi.fn();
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
  setTouchDevice(false);
  vi.unstubAllGlobals();
});

/** Mounts the open menu over real signals, as a list view would. */
function setup(options: { sort?: Sort; sortDisabledReason?: string } = {}) {
  const [layout, setLayout] = createSignal<Layout>('list');
  const [group, setGroup] = createSignal<Group>('none');
  const [sort, setSort] = createSignal<Sort>(options.sort ?? 'updated');
  render(() => (
    <ListViewMenu
      open
      layout={{ value: layout(), options: LAYOUTS, onChange: setLayout }}
      group={{ value: group(), options: GROUPS, onChange: setGroup }}
      sort={{
        value: sort(),
        options: SORTS,
        onChange: setSort,
        disabledReason: options.sortDisabledReason,
      }}
    />
  ));
  return { layout, group, sort, panel: within(screen.getByRole('dialog')) };
}

/**
 * The menu over one switch, a sort and columns. The switches array is rebuilt
 * on every toggle, as a list view builds it from its state. `open` false
 * mounts the menu closed and presses its button.
 */
function setupSwitch(options: { open: boolean }) {
  const [subtasks, setSubtasks] = createSignal(false);
  render(() => (
    <ListViewMenu
      open={options.open || undefined}
      sort={{ value: 'updated', options: SORTS, onChange: () => {} }}
      switches={[
        {
          id: 'subtasks',
          label: 'Show subtasks',
          checked: subtasks(),
          onChange: setSubtasks,
        },
      ]}
      columns={{
        items: COLUMNS,
        modified: false,
        onToggle: () => {},
        onReset: () => {},
      }}
    />
  ));
  if (!options.open) {
    fireEvent.click(screen.getByRole('button', { name: 'Display' }));
  }
  const panel = within(screen.getByRole('dialog'));
  /** The name of each switch of the panel, top to bottom. */
  const switches = () =>
    panel
      .getAllByRole<HTMLInputElement>('switch')
      .map((input) => input.parentElement?.textContent);
  return { subtasks, panel, switches };
}

/** Whether `later` comes after `earlier` in reading order. */
const follows = (later: Element, earlier: Element) =>
  Boolean(
    earlier.compareDocumentPosition(later) & Node.DOCUMENT_POSITION_FOLLOWING
  );

/** Opens the select named `name` from the keyboard and picks `option`. */
async function choose(name: string, option: string) {
  const trigger = screen.getByRole('button', { name: new RegExp(name) });
  fireEvent.keyDown(trigger, { key: 'ArrowDown' });
  const item = await screen.findByRole('option', { name: option });
  fireEvent.pointerDown(item, { pointerType: 'mouse' });
  fireEvent.pointerUp(item, { pointerType: 'mouse' });
  fireEvent.click(item);
}

/** Each pill of the Columns group in order: its label and whether it's pressed. */
function pillsIn(container: ReturnType<typeof within>) {
  return within(container.getByRole('group', { name: 'Columns' }))
    .getAllByRole('button')
    .map((pill) => [pill.textContent, pill.getAttribute('aria-pressed')]);
}

/**
 * Mounts the open menu with List options over a real column list, and opens
 * the columns menu from its Display row.
 */
function setupColumns(initial: ListViewColumnItem<string>[] = COLUMNS) {
  const [items, setItems] = createSignal(initial);
  render(() => (
    <ListViewMenu
      open
      columns={{
        items: items(),
        modified: items() !== initial,
        onToggle: (id) =>
          setItems((current) =>
            current.map((item) =>
              item.id === id ? { ...item, shown: !item.shown } : item
            )
          ),
        onReset: () => setItems(initial),
      }}
    />
  ));
  const panel = within(screen.getByRole('dialog'));
  fireEvent.keyDown(panel.getByRole('button', { name: 'Display' }), {
    key: 'ArrowDown',
  });
  const menu = within(screen.getByRole('menu'));
  /** Each row of the columns menu in order: its label and whether it's checked. */
  const columns = () =>
    menu
      .queryAllByRole('menuitemcheckbox')
      .map((row) => [row.textContent, row.getAttribute('aria-checked')]);
  return { panel, menu, columns };
}

/** Chooses a row of an open menu with the pointer: a menu item acts on pointerup. */
function select(row: HTMLElement) {
  fireEvent(row, new MouseEvent('pointerup', { button: 0, bubbles: true }));
}

it('changes the layout from its tabs', () => {
  const { layout, panel } = setup();

  fireEvent.click(panel.getByRole('radio', { name: 'Board' }));

  expect(layout()).toBe('board');
  expect(panel.getByRole('radio', { name: 'Board' })).toHaveProperty(
    'checked',
    true
  );
});

it('changes the grouping and the sort from their selects', async () => {
  const { group, sort, panel } = setup();

  await choose('Grouping', 'Status');
  await choose('Sort', 'Created');

  expect(group()).toBe('status');
  expect(sort()).toBe('created');
  expect(panel.getByRole('button', { name: /Grouping/ }).textContent).toContain(
    'Status'
  );
});

// A view swaps its grouping options with its layout. The select then holds a
// new option object for the same choice, which is not a change by the person.
it('reports no change when its options are replaced and the chosen one stays', () => {
  const [options, setOptions] = createSignal(GROUPS);
  const changes: Group[] = [];
  render(() => (
    <ListViewMenu
      open
      group={{
        value: 'status',
        options: options(),
        onChange: (group: Group) => changes.push(group),
      }}
    />
  ));

  setOptions(
    GROUPS.filter((option) => option.id !== 'none').map((option) => ({
      ...option,
    }))
  );

  expect(changes).toEqual([]);
  expect(
    screen.getByRole('button', { name: /Grouping/ }).textContent
  ).toContain('Status');
});

it('shows why sorting is off in place of the sort and disables it', () => {
  const { panel } = setup({ sortDisabledReason: 'Search order' });

  const sort = panel.getByRole('button', { name: /Sort/ });

  expect(sort.textContent).toContain('Search order');
  expect(sort.textContent).not.toContain('Updated');
  expect(sort).toHaveProperty('disabled', true);
});

// A search can order by something the sort options don't list.
it('shows why sorting is off when the sort is none of the options', () => {
  const { panel } = setup({
    sort: 'relevance',
    sortDisabledReason: 'Search order',
  });

  expect(panel.getByRole('button', { name: /Sort/ }).textContent).toContain(
    'Search order'
  );
});

it('draws a switch below the sort, above the columns', () => {
  const { panel, switches } = setupSwitch({ open: true });

  expect(switches()[0]).toBe('Show subtasks');
  expect(
    follows(
      panel.getByRole('switch', { name: 'Show subtasks' }),
      panel.getByRole('button', { name: /Sort/ })
    )
  ).toBe(true);
});

it('reports a press on a switch and keeps focus on it', () => {
  const { subtasks, panel } = setupSwitch({ open: true });
  const toggle = panel.getByRole<HTMLInputElement>('switch', {
    name: 'Show subtasks',
  });
  toggle.focus();

  fireEvent.click(toggle);

  expect(subtasks()).toBe(true);
  // The caller rebuilt its switches; the pressed one is still the same element.
  expect(toggle.isConnected).toBe(true);
  expect(toggle.checked).toBe(true);
  expect(document.activeElement).toBe(toggle);

  fireEvent.click(toggle);

  expect(subtasks()).toBe(false);
  expect(toggle.checked).toBe(false);
});

it('lists the columns in a menu in the order the caller gives', () => {
  const { columns } = setupColumns();

  expect(columns()).toEqual([
    ['Status', 'true'],
    ['Priority', 'false'],
    ['Assignee', 'true'],
    ['Due date', 'false'],
  ]);
});

it('lists built-in columns first and custom ones under their own heading', () => {
  const { menu } = setupColumns([
    { id: 'status', label: 'Status', shown: true },
    { id: 'property:a', label: 'Effort', shown: false, custom: true },
    { id: 'priority', label: 'Priority', shown: false },
  ]);
  const rowsOf = (group: string) =>
    within(menu.getByRole('group', { name: group }))
      .getAllByRole('menuitemcheckbox')
      .map((row) => row.textContent);

  expect(rowsOf('Built-in')).toEqual(['Status', 'Priority']);
  expect(rowsOf('Custom')).toEqual(['Effort']);
});

it('has no Custom group without custom columns', () => {
  const { menu } = setupColumns();

  expect(menu.getByRole('group', { name: 'Built-in' })).toBeTruthy();
  expect(menu.queryByRole('group', { name: 'Custom' })).toBeNull();
});

it('toggles a column in place and stays open on the same row', () => {
  const { menu, columns } = setupColumns();
  const priority = menu.getByRole('menuitemcheckbox', { name: 'Priority' });

  select(priority);

  expect(columns()).toEqual([
    ['Status', 'true'],
    ['Priority', 'true'],
    ['Assignee', 'true'],
    ['Due date', 'false'],
  ]);
  // The groups are built again on every toggle; the chosen row is the same
  // element, so its highlight and focus stay.
  expect(priority.isConnected).toBe(true);
  expect(screen.getByRole('menu')).toBeTruthy();
});

it('filters the columns by the search text', () => {
  const { menu, columns } = setupColumns([
    ...COLUMNS,
    { id: 'property:a', label: 'Effort', shown: false, custom: true },
  ]);
  const search = menu.getByRole('textbox', { name: 'Search columns' });

  fireEvent.input(search, { target: { value: 'DU' } });
  expect(columns()).toEqual([['Due date', 'false']]);
  expect(menu.queryByRole('group', { name: 'Custom' })).toBeNull();

  fireEvent.input(search, { target: { value: 'eff' } });
  expect(columns()).toEqual([['Effort', 'false']]);

  fireEvent.input(search, { target: { value: 'nothing like it' } });
  expect(columns()).toEqual([]);
});

it('enables Reset only while the columns are modified, and Reset undoes a toggle', () => {
  const { menu, columns } = setupColumns();
  const reset = () => menu.getByRole('menuitem', { name: 'Reset to default' });
  expect(reset().getAttribute('aria-disabled')).toBe('true');

  select(menu.getByRole('menuitemcheckbox', { name: 'Priority' }));
  expect(reset().getAttribute('aria-disabled')).not.toBe('true');
  select(reset());

  expect(columns()).toEqual([
    ['Status', 'true'],
    ['Priority', 'false'],
    ['Assignee', 'true'],
    ['Due date', 'false'],
  ]);
  expect(reset().getAttribute('aria-disabled')).toBe('true');
});

it('shows Reset layout only while the layout is modified', () => {
  const { panel, menu } = setupColumns();
  // The open columns menu is modal and hides the Display menu from the
  // accessibility tree; the row is still there to read.
  const resetLayout = () =>
    panel.queryByRole('button', { name: 'Reset layout', hidden: true });
  expect(resetLayout()).toBeNull();

  select(menu.getByRole('menuitemcheckbox', { name: 'Priority' }));
  fireEvent.click(
    panel.getByRole('button', { name: 'Reset layout', hidden: true })
  );

  expect(resetLayout()).toBeNull();
  expect(
    menu
      .getByRole('menuitemcheckbox', { name: 'Priority' })
      .getAttribute('aria-checked')
  ).toBe('false');
});

it("draws the caller's List options rows before Display", () => {
  render(() => (
    <ListViewMenu
      open
      listProperties={<span>Subtask depth</span>}
      columns={{
        items: COLUMNS,
        modified: false,
        onToggle: () => {},
        onReset: () => {},
      }}
    />
  ));
  const panel = within(screen.getByRole('dialog'));

  expect(
    follows(
      panel.getByRole('button', { name: 'Display' }),
      panel.getByText('Subtask depth')
    )
  ).toBe(true);
});

it('keeps the Display menu open when a List options select changes', async () => {
  const [depth, setDepth] = createSignal<'1' | '2'>('1');
  const openChanges: boolean[] = [];
  render(() => (
    <ListViewMenu
      open
      onOpenChange={(open) => openChanges.push(open)}
      listProperties={
        <SelectionRow
          label="Subtask depth"
          selection={{
            value: depth(),
            options: [
              { id: '1', label: '1 level' },
              { id: '2', label: '2 levels' },
            ],
            onChange: setDepth,
          }}
        />
      }
    />
  ));

  await choose('Subtask depth', '2 levels');

  expect(depth()).toBe('2');
  expect(openChanges).not.toContain(false);
});

describe('on a touch device', () => {
  beforeEach(() => setTouchDevice(true));

  /** Mounts the closed menu over real signals and presses its button. */
  function openSheet(options: { sortDisabledReason?: string } = {}) {
    const [layout, setLayout] = createSignal<Layout>('list');
    const [group, setGroup] = createSignal<Group>('none');
    const [sort, setSort] = createSignal<Sort>('updated');
    render(() => (
      <ListViewMenu
        layout={{ value: layout(), options: LAYOUTS, onChange: setLayout }}
        group={{
          value: group(),
          // Rebuilt on every change, as a list view's options often are.
          options: GROUPS.map((option) => ({ ...option })),
          onChange: setGroup,
        }}
        sort={{
          value: sort(),
          options: SORTS,
          onChange: setSort,
          disabledReason: options.sortDisabledReason,
        }}
      />
    ));
    expect(screen.queryByRole('dialog')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Display' }));
    return { group, sort, sheet: within(screen.getByRole('dialog')) };
  }

  it('reports a press on the chosen sort apart from a change', () => {
    const picks: string[] = [];
    render(() => (
      <ListViewMenu
        open
        sort={{
          value: 'updated',
          options: SORTS,
          onChange: (sort: Sort) => picks.push(`change ${sort}`),
          onPickAgain: (sort: Sort) => picks.push(`again ${sort}`),
        }}
      />
    ));
    const sheet = within(screen.getByRole('dialog'));

    fireEvent.click(sheet.getByRole('radio', { name: 'Updated' }));
    fireEvent.click(sheet.getByRole('radio', { name: 'Created' }));

    expect(picks).toEqual(['again updated', 'change created']);
  });

  it('opens a sheet with the grouping and the sort, and no layout', () => {
    const { sheet } = openSheet();

    expect(sheet.getByRole('radiogroup', { name: 'Group by' })).toBeTruthy();
    expect(sheet.getByRole('radiogroup', { name: 'Sort' })).toBeTruthy();
    expect(sheet.queryByRole('radio', { name: 'Board' })).toBeNull();
  });

  it('changes the grouping and the sort from their rows', () => {
    const { group, sort, sheet } = openSheet();
    const status = sheet.getByRole('radio', { name: 'Status' });

    fireEvent.click(status);
    fireEvent.click(sheet.getByRole('radio', { name: 'Created' }));

    expect(group()).toBe('status');
    expect(sort()).toBe('created');
    // The caller rebuilt its options; the pressed row is still the same one.
    expect(status.isConnected).toBe(true);
    expect(status.getAttribute('aria-checked')).toBe('true');
    expect(
      sheet.getByRole('radio', { name: 'None' }).getAttribute('aria-checked')
    ).toBe('false');
  });

  it('shows why sorting is off in place of the sort rows', () => {
    const { sheet } = openSheet({ sortDisabledReason: 'Search order' });

    expect(sheet.getByText('Search order')).toBeTruthy();
    expect(sheet.queryByRole('radiogroup', { name: 'Sort' })).toBeNull();
    expect(sheet.queryByRole('radio', { name: 'Updated' })).toBeNull();
  });

  it('draws a switch below the sort rows, above the columns, and reports a press', () => {
    const { subtasks, panel, switches } = setupSwitch({ open: false });
    const toggle = panel.getByRole<HTMLInputElement>('switch', {
      name: 'Show subtasks',
    });

    expect(switches()[0]).toBe('Show subtasks');
    expect(follows(toggle, panel.getByRole('radio', { name: 'Created' }))).toBe(
      true
    );

    fireEvent.click(toggle);

    expect(subtasks()).toBe(true);
    expect(toggle.checked).toBe(true);
  });

  /** Mounts the closed menu over a real column list and presses its button. */
  function openColumnsSheet(initial: ListViewColumnItem<string>[] = COLUMNS) {
    const [items, setItems] = createSignal(initial);
    render(() => (
      <ListViewMenu
        columns={{
          items: items(),
          modified: items() !== initial,
          onToggle: (id) =>
            setItems((current) =>
              current.map((item) =>
                item.id === id ? { ...item, shown: !item.shown } : item
              )
            ),
          onReset: () => setItems(initial),
        }}
      />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'Display' }));
    const sheet = within(screen.getByRole('dialog'));
    return { sheet, columns: () => pillsIn(sheet) };
  }

  it('has no Columns section unless the caller passes columns', () => {
    const { sheet } = openSheet();

    expect(sheet.queryByRole('group', { name: 'Columns' })).toBeNull();
    expect(sheet.queryByRole('button', { name: 'Status' })).toBeNull();
  });

  it('toggles the column whose pill is pressed, and Reset undoes it', () => {
    const { sheet, columns } = openColumnsSheet();
    const reset = sheet.getByRole('button', { name: 'Reset to default' });
    expect(reset).toHaveProperty('disabled', true);

    fireEvent.click(sheet.getByRole('button', { name: 'Priority' }));

    expect(columns()).toEqual([
      ['Status', 'true'],
      ['Priority', 'true'],
      ['Assignee', 'true'],
      ['Due date', 'false'],
    ]);

    fireEvent.click(reset);

    expect(columns()).toEqual([
      ['Status', 'true'],
      ['Priority', 'false'],
      ['Assignee', 'true'],
      ['Due date', 'false'],
    ]);
  });

  it('shows the same pills as the popover, and keeps focus on a pressed one', () => {
    const { sheet, columns } = openColumnsSheet();
    expect(columns()).toEqual([
      ['Status', 'true'],
      ['Priority', 'false'],
      ['Assignee', 'true'],
      ['Due date', 'false'],
    ]);
    const due = sheet.getByRole('button', { name: 'Due date' });
    due.focus();

    fireEvent.click(due);

    expect(due.getAttribute('aria-pressed')).toBe('true');
    expect(document.activeElement).toBe(due);
  });
});
