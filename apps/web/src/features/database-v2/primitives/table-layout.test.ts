import type { ViewLayout } from '@service-storage/generated/schemas/viewLayout';
import { describe, expect, it } from 'vitest';
import type { DatabaseViewColumn } from '../../database/core/database-view';
import {
  pinnedOffset,
  TABLE_DISPLAY,
  tableColumns,
  tableLook,
} from './table-layout';

const column = (id: string): DatabaseViewColumn => ({
  id,
  name: id,
  dataType: 'STRING',
  isMultiSelect: false,
  options: [],
  writable: true,
});

const COLUMNS = ['name', 'status', 'owner', 'due'].map(column);

const layout = (...order: string[]): ViewLayout => ({
  kind: 'table',
  columns: order.map((id) => ({ column: id, width: null })),
});

const ids = (result: ReturnType<typeof tableColumns>) =>
  result.shown.map((entry) => entry.column.id);

describe('tableColumns', () => {
  it('draws every column in the table order when the view says nothing', () => {
    const result = tableColumns(layout(), null, COLUMNS);
    expect(ids(result)).toEqual(['name', 'status', 'owner', 'due']);
    expect(result.pinned).toBe(0);
  });

  it('keeps the layout order and leaves hidden columns out', () => {
    const result = tableColumns(
      layout('due', 'name'),
      { hiddenColumns: ['status'] },
      COLUMNS
    );
    expect(ids(result)).toEqual(['due', 'name', 'owner']);
  });

  it('pins the first shown columns, skipping a hidden one', () => {
    const result = tableColumns(
      layout(),
      { pinnedColumns: 2, hiddenColumns: ['name'] },
      COLUMNS
    );
    expect(ids(result).slice(0, result.pinned)).toEqual(['status', 'owner']);
  });

  it('never pins more columns than it shows', () => {
    const result = tableColumns(
      layout(),
      { pinnedColumns: 9, hiddenColumns: ['owner', 'due'] },
      COLUMNS
    );
    expect(result.pinned).toBe(2);
  });

  it('gives the first shown column the title width, and stored widths in px', () => {
    const result = tableColumns(
      {
        kind: 'table',
        columns: [
          { column: 'status', width: null },
          { column: 'name', width: 150 },
        ],
      },
      null,
      COLUMNS
    );
    expect(result.shown[0]?.track).toContain('--database-title-column-width');
    expect(result.shown[1]?.track).toBe('150px');
    expect(result.shown[2]?.track).toBe('12rem');
  });

  it('draws no columns for a board layout beyond the table order', () => {
    const result = tableColumns(
      {
        kind: 'board',
        groupBy: 'status',
        cardFields: [],
        hideEmptyLanes: false,
        lanes: [],
        title: 'name',
      },
      { hiddenColumns: ['due'] },
      COLUMNS
    );
    expect(ids(result)).toEqual(['name', 'status', 'owner']);
  });
});

describe('pinnedOffset', () => {
  it('sticks each pinned column after the row number and the pinned columns before it', () => {
    const { shown } = tableColumns(
      {
        kind: 'table',
        columns: [
          { column: 'name', width: 200 },
          { column: 'status', width: 100 },
        ],
      },
      { pinnedColumns: 2 },
      COLUMNS
    );
    expect(pinnedOffset(shown, 0)).toBe('2.75rem');
    expect(pinnedOffset(shown, 2)).toBe('calc(2.75rem + 200px + 100px)');
  });
});

describe('tableLook', () => {
  it('fills in the defaults', () => {
    expect(tableLook(null)).toEqual({
      rowHeight: TABLE_DISPLAY.rowHeight.compact,
      stripes: TABLE_DISPLAY.stripes,
    });
  });

  it('reads the view row height and stripes', () => {
    expect(tableLook({ rowHeight: 'tall', stripes: false })).toEqual({
      rowHeight: TABLE_DISPLAY.rowHeight.tall,
      stripes: false,
    });
  });
});
