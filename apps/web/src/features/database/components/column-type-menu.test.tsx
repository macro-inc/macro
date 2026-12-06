import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { okAsync } from 'neverthrow';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type {
  DatabaseColumnCasts,
  DatabaseColumnConversion,
  DatabaseColumnTypeChange,
  DatabaseRelationTargets,
  DatabaseSchemaChange,
} from '../core/column-schema';
import type { DatabaseViewColumn } from '../core/database-view';
import { DatabaseColumnHeader } from './database-column-header';

vi.mock('../../../lib/core/mobile/isMobile', () => ({ isMobile: () => false }));

const column: DatabaseViewColumn = {
  id: 'price',
  name: 'Price',
  dataType: 'STRING',
  isMultiSelect: false,
  options: [],
  writable: true,
};

const casts: DatabaseColumnCasts = {
  status: 'ready',
  version: 4,
  casts: [
    {
      target: { dataType: 'STRING', isMultiSelect: false, relation: false },
      cast: { verdict: 'safe' },
    },
    {
      target: { dataType: 'NUMBER', isMultiSelect: false, relation: false },
      cast: {
        verdict: 'checked',
        failures: 3,
        summary: "3 values aren't numbers",
        examples: ['TBD', 'n/a', '12.5.0'],
      },
    },
    {
      target: {
        dataType: 'NUMBER',
        isMultiSelect: false,
        relation: false,
        percentage: true,
      },
      cast: {
        verdict: 'checked',
        failures: 3,
        summary: "3 values aren't numbers",
        examples: ['TBD', 'n/a', '12.5.0'],
      },
    },
    {
      target: {
        dataType: 'SELECT_STRING',
        isMultiSelect: false,
        relation: false,
      },
      cast: {
        verdict: 'checked',
        failures: 0,
        summary: undefined,
        examples: [],
      },
    },
    {
      target: {
        dataType: 'ENTITY',
        isMultiSelect: false,
        specificEntityType: 'USER',
        relation: false,
      },
      cast: {
        verdict: 'never',
        reason: 'Only an empty column can become a reference column.',
      },
    },
  ],
};

let menuStyles: HTMLStyleElement;
beforeEach(() => {
  vi.stubGlobal('scrollTo', vi.fn());
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  menuStyles = document.createElement('style');
  menuStyles.textContent = '[role=menu] { animation-name: none; }';
  document.head.append(menuStyles);
});
afterEach(() => {
  cleanup();
  menuStyles.remove();
  vi.unstubAllGlobals();
});

function renderHeader(
  shownColumn = column,
  shownCasts = casts,
  relationTables?: DatabaseRelationTargets
) {
  const changeType = vi.fn<
    (columnId: string, change: DatabaseColumnTypeChange) => DatabaseSchemaChange
  >(() => okAsync(undefined));
  const convert = vi.fn<
    (
      columnId: string,
      conversion: DatabaseColumnConversion
    ) => DatabaseSchemaChange<string>
  >(() => okAsync('price-number'));
  const opened: string[] = [];
  render(() => (
    <DatabaseColumnHeader
      column={shownColumn}
      canRename
      onRename={vi.fn(() => okAsync(undefined))}
      onSort={vi.fn()}
      onChangeType={changeType}
      onConvert={convert}
      relationTables={relationTables}
      columnCasts={(columnId, open) => () => {
        if (open()) opened.push(columnId);
        return shownCasts;
      }}
    />
  ));
  return { changeType, convert, opened };
}

async function openTypeMenu() {
  fireEvent.keyDown(screen.getByRole('columnheader', { name: 'Price' }), {
    key: 'Enter',
  });
  const submenu = await screen.findByRole('menuitem', { name: 'Change type' });
  submenu.focus();
  fireEvent.keyDown(submenu, { key: 'ArrowRight' });
}

function choose(item: HTMLElement) {
  fireEvent(item, new MouseEvent('pointerup', { button: 0, bubbles: true }));
}

it('lists only the types the column can become', async () => {
  const { opened } = renderHeader();
  await openTypeMenu();

  expect(await screen.findByRole('menuitem', { name: /^Number/ })).toBeTruthy();
  expect(screen.queryByRole('menuitem', { name: /^People/ })).toBeNull();
  expect(opened).toContain('price');
});

it.each([
  ['SELECT_STRING', false, 'Select'],
  ['SELECT_NUMBER', false, 'Select'],
  ['SELECT_NUMBER', true, 'Multi-select'],
  ['TAG', true, 'Multi-select'],
] as const)(
  'marks %s, multi=%s as current without rewriting it',
  async (dataType, isMultiSelect, label) => {
    const { changeType, convert } = renderHeader({
      ...column,
      dataType,
      isMultiSelect,
    });
    await openTypeMenu();
    const current = await screen.findByRole('menuitem', {
      name: label,
      current: true,
    });
    expect(current.querySelector('svg:last-child')).toBeTruthy();
    choose(current);
    expect(changeType).not.toHaveBeenCalled();
    expect(convert).not.toHaveBeenCalled();
  }
);

it('turns an empty column into a Projects column', async () => {
  const { changeType } = renderHeader(column, {
    status: 'ready',
    version: 7,
    casts: [
      {
        target: {
          dataType: 'ENTITY',
          isMultiSelect: false,
          specificEntityType: 'INITIATIVE',
          relation: false,
        },
        cast: { verdict: 'safe' },
      },
    ],
  });
  await openTypeMenu();

  choose(await screen.findByRole('menuitem', { name: 'Projects' }));
  expect(changeType).toHaveBeenCalledWith('price', {
    to: { type: 'entity', target: 'INITIATIVE', multi: false },
    baseVersion: 7,
  });
});

it.each(['USER', 'DOCUMENT', 'TASK', 'INITIATIVE'] as const)(
  'marks a multi-valued %s reference as current without rewriting it',
  async (specificEntityType) => {
    const { changeType, convert } = renderHeader({
      ...column,
      dataType: 'ENTITY',
      specificEntityType,
      isMultiSelect: true,
    });
    await openTypeMenu();
    const current = await screen.findByRole('menuitem', { current: true });
    choose(current);
    expect(changeType).not.toHaveBeenCalled();
    expect(convert).not.toHaveBeenCalled();
  }
);

it('keeps the current type visible when conversion is blocked', async () => {
  renderHeader(column, {
    status: 'ready',
    version: 4,
    casts: [
      {
        target: { dataType: 'STRING', isMultiSelect: false, relation: false },
        cast: { verdict: 'never', reason: 'A board groups by this column.' },
      },
    ],
  });
  await openTypeMenu();
  expect(
    await screen.findByRole('menuitem', { name: 'Text', current: true })
  ).toBeTruthy();
});

it('offers a checked type with failures as a new column, never as a type change', async () => {
  const { changeType, convert } = renderHeader();
  await openTypeMenu();

  const number = await screen.findByRole('menuitem', { name: 'Number' });
  expect(number.textContent).toContain("3 values aren't numbers");
  expect(number.textContent).toContain('Converts into a new column');
  choose(number);

  const dialog = await screen.findByRole('dialog');
  expect(dialog.textContent).toContain("3 values don't fit Number");
  expect(dialog.textContent).toContain(
    'A new Number column will be added next to this one with the values that convert'
  );
  expect(dialog.textContent).toContain('TBD');
  expect(dialog.textContent).toContain('n/a');
  expect(dialog.textContent).toContain('12.5.0');
  fireEvent.click(
    screen.getByRole('button', { name: 'Convert into a new column' })
  );
  await waitFor(() =>
    expect(convert).toHaveBeenCalledExactlyOnceWith('price', {
      to: { type: 'number' },
      label: 'Number',
      columnName: 'Price',
    })
  );
  expect(changeType).not.toHaveBeenCalled();
});

it('applies a type every value fits directly, against the version its dry run read', async () => {
  const { changeType } = renderHeader();
  await openTypeMenu();

  choose(await screen.findByRole('menuitem', { name: 'Select' }));

  await waitFor(() =>
    expect(changeType).toHaveBeenCalledExactlyOnceWith('price', {
      to: { type: 'select', multi: false },
      baseVersion: 4,
    })
  );
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('links a column to a table in another database the viewer can reach', async () => {
  const { changeType } = renderHeader(
    column,
    {
      status: 'ready',
      version: 4,
      casts: [
        {
          target: { dataType: 'ENTITY', isMultiSelect: true, relation: true },
          cast: { verdict: 'safe' },
        },
      ],
    },
    {
      here: [{ databaseId: 'sales', tableId: 'deals', name: 'Deals' }],
      elsewhere: [
        {
          databaseId: 'crm',
          name: 'CRM',
          tables: [{ databaseId: 'crm', tableId: 'clients', name: 'Clients' }],
        },
      ],
    }
  );
  await openTypeMenu();

  expect(await screen.findByRole('menuitem', { name: 'Deals' })).toBeTruthy();
  const crm = await screen.findByRole('menuitem', { name: 'CRM' });
  crm.focus();
  fireEvent.keyDown(crm, { key: 'ArrowRight' });
  choose(await screen.findByRole('menuitem', { name: 'Clients' }));

  await waitFor(() =>
    expect(changeType).toHaveBeenCalledExactlyOnceWith('price', {
      to: { type: 'relation', database: 'crm', table: 'clients' },
      baseVersion: 4,
    })
  );
});

it('marks the linked table in another database as the current type', async () => {
  renderHeader(
    {
      ...column,
      dataType: 'ENTITY',
      isMultiSelect: true,
      relation: { databaseId: 'crm', tableId: 'clients' },
    },
    { status: 'ready', version: 4, casts: [] },
    {
      here: [{ databaseId: 'sales', tableId: 'clients', name: 'Clients' }],
      elsewhere: [
        {
          databaseId: 'crm',
          name: 'CRM',
          tables: [{ databaseId: 'crm', tableId: 'clients', name: 'Clients' }],
        },
      ],
    }
  );
  await openTypeMenu();

  const here = await screen.findByRole('menuitem', { name: 'Clients' });
  expect(here.getAttribute('aria-current')).toBeNull();
  const crm = await screen.findByRole('menuitem', { name: 'CRM' });
  crm.focus();
  fireEvent.keyDown(crm, { key: 'ArrowRight' });
  await waitFor(() =>
    expect(
      screen
        .getAllByRole('menuitem', { name: 'Clients' })
        .map((item) => item.getAttribute('aria-current'))
    ).toEqual([null, 'true'])
  );
});
