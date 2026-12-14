import type { ColumnLayout } from '@app/components/list/columns/column-layout';
import { ListColumnHeader } from '@app/components/list/ListColumnHeader';
import type { PropertyDefinitionDomain } from '@property/types';
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import { createSignal, For, type JSX } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { isTaskListColumn } from '../../core/task-columns';
import {
  createTaskColumns,
  type TaskColumns,
} from '../../primitives/create-task-columns';
import {
  TaskColumnHeaderMenu,
  type TaskColumnSortDirection,
} from './TaskColumnHeaderMenu';

const SPRINT: PropertyDefinitionDomain = {
  id: 'sprint',
  displayName: 'Sprint',
  valueType: 'STRING',
  isMultiSelect: false,
  isMetadata: false,
  isSystem: false,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
};

// jsdom cannot scroll; a closing menu puts the page's scroll back.
vi.spyOn(window, 'scrollTo').mockImplementation(() => {});

// jsdom runs no animation: a menu with one would never close.
let menuStyles: HTMLStyleElement;
beforeEach(() => {
  menuStyles = document.createElement('style');
  menuStyles.textContent = '[role=menu] { animation-name: none; }';
  document.head.append(menuStyles);
});

let unmount = () => {};
afterEach(() => {
  unmount();
  unmount = () => {};
  menuStyles.remove();
});

/**
 * A header row of a real column controller, in the menu. The title and Due
 * date can sort; the sort is a signal here.
 */
function mountHeader(
  stored?: ColumnLayout,
  disabled = false,
  cell: (column: { id: string; label: string }) => JSX.Element = (column) => (
    <span role="columnheader" data-column={column.id}>
      <button type="button">{column.label}</button>
    </span>
  )
) {
  const [sort, setSort] = createSignal<{
    column: string;
    direction: TaskColumnSortDirection;
  }>();
  let columns!: TaskColumns;
  const sortOf = (column: string) =>
    column === 'content' || column === 'dueDate'
      ? {
          direction: () =>
            sort()?.column === column ? sort()?.direction : undefined,
          setDirection: (direction: TaskColumnSortDirection) =>
            setSort({ column, direction }),
        }
      : undefined;

  function Header() {
    const [state, setState] = createStore({ columns: stored });
    columns = createTaskColumns({
      layout: () => 'list',
      columns: () => state.columns,
      setColumns: (next) => setState('columns', next),
      host: {},
      flag: () => true,
      useDefinitions: () => () => [SPRINT],
    });
    const shown = () =>
      columns
        .shown()
        .map(({ spec }) => spec)
        .filter(isTaskListColumn);
    return (
      <TaskColumnHeaderMenu
        columns={columns}
        shown={shown()}
        sortOf={sortOf}
        disabled={disabled}
      >
        <div role="grid">
          <div role="row">
            <span role="columnheader" data-column="indicator" />
            <span role="columnheader" data-column="content">
              <button type="button">Task</button>
            </span>
            <For each={shown()}>{cell}</For>
          </div>
        </div>
      </TaskColumnHeaderMenu>
    );
  }
  const view = render(() => <Header />);
  unmount = view.unmount;

  const header = (label: string) => view.getByRole('button', { name: label });
  return {
    view,
    sort,
    order: () => columns.shown().map(({ spec }) => spec.id),
    open: async (label: string) => {
      fireEvent.contextMenu(header(label));
      return screen.findByRole('menu');
    },
    item: (name: string) =>
      screen.queryByRole('menuitem', { name }) ??
      screen.queryByRole('menuitemradio', { name }),
    /** Picks a menu item with the mouse and waits for the menu to close. */
    pick: async (item: HTMLElement | null) => {
      fireEvent(
        item!,
        new MouseEvent('pointerup', { bubbles: true, button: 0 })
      );
      await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
    },
    header,
  };
}

it('hides the column it opened on, and offers no Hide on the title', async () => {
  const header = mountHeader();
  await header.open('Project');
  await header.pick(header.item('Hide column'));
  expect(header.order()).toEqual([
    'dueDate',
    'assignees',
    'tags',
    'timestamp',
    'createdBy',
  ]);

  await header.open('Task');
  expect(header.item('Hide column')).toBeNull();
});

it('moves a column one place, and disables a move past an end or of the title', async () => {
  const header = mountHeader([
    { id: 'dueDate' },
    { id: 'initiative' },
    { id: 'assignees' },
  ]);
  await header.open('Assignees');
  await header.pick(header.item('Move left'));
  expect(header.order()).toEqual(['dueDate', 'assignees', 'initiative']);

  await header.open('Due date');
  await header.pick(header.item('Move right'));
  expect(header.order()).toEqual(['assignees', 'dueDate', 'initiative']);

  await header.open('Assignees');
  expect(header.item('Move left')?.getAttribute('aria-disabled')).toBe('true');
  fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
  await header.open('Project');
  expect(header.item('Move right')?.getAttribute('aria-disabled')).toBe('true');
  fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
  await header.open('Task');
  expect(header.item('Move left')?.getAttribute('aria-disabled')).toBe('true');
  expect(header.item('Move right')?.getAttribute('aria-disabled')).toBe('true');
});

it('adds a hidden column, a custom property too, right after the column it opened on', async () => {
  const header = mountHeader([{ id: 'dueDate' }, { id: 'assignees' }]);
  await header.open('Due date');
  fireEvent.keyDown(header.item('Add column')!, { key: 'ArrowRight' });
  const submenu = (await screen.findAllByRole('menu'))[1]!;
  expect(
    within(submenu)
      .getAllByRole('menuitem')
      .map((item) => item.textContent)
  ).toEqual([
    'Project',
    'Tags',
    'Parent task',
    'Updated',
    'Created by',
    'Sprint',
  ]);

  await header.pick(within(submenu).getByRole('menuitem', { name: 'Sprint' }));
  expect(header.order()).toEqual(['dueDate', 'property:sprint', 'assignees']);

  // From the title it goes first.
  await header.open('Task');
  fireEvent.keyDown(header.item('Add column')!, { key: 'ArrowRight' });
  const fromTitle = (await screen.findAllByRole('menu'))[1]!;
  await header.pick(
    within(fromTitle).getByRole('menuitem', { name: 'Project' })
  );
  expect(header.order()).toEqual([
    'initiative',
    'dueDate',
    'property:sprint',
    'assignees',
  ]);
});

it('sorts by a column that can sort and checks the current direction; other columns have no sort', async () => {
  const header = mountHeader();
  await header.open('Due date');
  expect(header.item('Sort ascending')?.getAttribute('aria-checked')).toBe(
    'false'
  );
  await header.pick(header.item('Sort descending'));
  expect(header.sort()).toEqual({ column: 'dueDate', direction: 'desc' });

  await header.open('Due date');
  expect(header.item('Sort descending')?.getAttribute('aria-checked')).toBe(
    'true'
  );
  fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });

  await header.open('Project');
  expect(header.item('Sort ascending')).toBeNull();
  expect(header.item('Hide column')).not.toBeNull();
});

it('opens on Shift+F10 and the menu key from a focused header, and gives the focus back', async () => {
  const header = mountHeader();
  header.header('Assignees').focus();
  fireEvent.keyDown(header.header('Assignees'), { key: 'F10', shiftKey: true });
  await screen.findByRole('menu');
  await header.pick(header.item('Move left'));
  expect(header.order()).toEqual([
    'dueDate',
    'assignees',
    'initiative',
    'tags',
    'timestamp',
    'createdBy',
  ]);
  await waitFor(() =>
    expect(document.activeElement).toBe(header.header('Assignees'))
  );

  fireEvent.keyDown(header.header('Assignees'), { key: 'ContextMenu' });
  await screen.findByRole('menu');
  await header.pick(header.item('Hide column'));
  expect(header.order()).not.toContain('assignees');
  // The hidden column's header is gone: the title takes the focus.
  await waitFor(() =>
    expect(document.activeElement).toBe(header.header('Task'))
  );
});

it('opens from the header menu button, with no sort, and marks the cell while open', async () => {
  const sortClick = vi.fn();
  const header = mountHeader(undefined, false, (column) => (
    <ListColumnHeader
      label={column.label}
      area={column.id}
      column={column.id}
      menu
      onClick={sortClick}
    />
  ));
  const cell = header.view.getByRole('columnheader', { name: 'Due date' });
  fireEvent.click(
    within(cell).getByRole('button', { name: 'Due date options' })
  );
  await screen.findByRole('menu');
  expect(header.item('Hide column')).not.toBeNull();
  expect(sortClick).not.toHaveBeenCalled();
  expect(cell.hasAttribute('data-menu-open')).toBe(true);

  fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
  await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
  expect(cell.hasAttribute('data-menu-open')).toBe(false);
});

it('opens no menu while disabled', () => {
  const header = mountHeader(undefined, true);
  fireEvent.contextMenu(header.header('Due date'));
  fireEvent.keyDown(header.header('Due date'), { key: 'F10', shiftKey: true });
  expect(screen.queryByRole('menu')).toBeNull();
});
