import { describe, expect, it } from 'vitest';
import type { DatabaseViewColumn } from './database-view';
import {
  formatCellValue,
  optimisticRows,
  rowTitle,
  tablePreviewEmptyHeight,
  tablePreviewRows,
} from './table';

describe('table preview', () => {
  const rows = [
    { rowId: 'first', cells: {} },
    { rowId: 'second', cells: {} },
    { rowId: 'third', cells: {} },
    { rowId: 'draft', cells: {} },
  ];
  const isUnsaved = (rowId: string) => rowId === 'draft';

  it('limits records without removing the new-row draft', () => {
    expect(
      tablePreviewRows(rows, 2, isUnsaved, undefined).map(({ rowId }) => rowId)
    ).toEqual(['first', 'second', 'draft']);
  });

  it('keeps an edited record visible within the limit when the order changes', () => {
    expect(
      tablePreviewRows(rows, 2, isUnsaved, 'third').map(({ rowId }) => rowId)
    ).toEqual(['first', 'third', 'draft']);
  });

  it('reserves space for three rows including the editable draft', () => {
    expect(tablePreviewEmptyHeight(0)).toBe(108);
    expect(tablePreviewEmptyHeight(1)).toBe(72);
    expect(tablePreviewEmptyHeight(4)).toBe(0);
  });
});

it('formats money with its row denomination without guessing absent row context', () => {
  const column: DatabaseViewColumn = {
    id: 'amount',
    name: 'Amount',
    dataType: 'NUMBER',
    writable: true,
    isMultiSelect: false,
    options: [],
    currencyColumnId: 'currency',
  };
  const amount = new Intl.NumberFormat(undefined, {
    maximumFractionDigits: 6,
  }).format(12.5);
  expect(formatCellValue(column, 12.5, { currency: 'EUR' })).toBe(
    `EUR ${amount}`
  );
  expect(formatCellValue(column, 12.5, {})).toBe(`USD ${amount}`);
  expect(formatCellValue(column, 12.5)).toBe('12.5');
});

describe('record title', () => {
  const entity: DatabaseViewColumn = {
    id: 'person',
    name: 'Person',
    dataType: 'ENTITY',
    specificEntityType: 'USER',
    writable: true,
    isMultiSelect: false,
    options: [],
  };

  it('keeps raw entity IDs out of titles when there is no text column', () => {
    expect(
      rowTitle({ rowId: 'row', cells: { person: 'macro|ada@example.com' } }, [
        entity,
      ])
    ).toBe('Linked record');
    expect(rowTitle({ rowId: 'row', cells: { person: null } }, [entity])).toBe(
      'Unnamed'
    );
  });

  it('names a record by the first column, even when a text column follows', () => {
    const name: DatabaseViewColumn = {
      ...entity,
      id: 'name',
      name: 'Name',
      dataType: 'STRING',
      specificEntityType: undefined,
    };
    expect(
      rowTitle(
        {
          rowId: 'row',
          cells: { person: 'macro|ada@example.com', name: 'Launch plan' },
        },
        [entity, name]
      )
    ).toBe('Linked record');
    expect(
      rowTitle(
        {
          rowId: 'row',
          cells: { person: 'macro|ada@example.com', name: 'Launch plan' },
        },
        [name, entity]
      )
    ).toBe('Launch plan');
    // Moving a custom column before a pipeline's primary reference keeps its identity.
    expect(
      rowTitle(
        {
          rowId: 'row',
          cells: { person: 'macro|ada@example.com', name: 'Launch plan' },
        },
        [name, { ...entity, primary: true }]
      )
    ).toBe('Linked record');
  });
});

describe('optimistic rows', () => {
  it('keeps each row no write touches as the very same row', () => {
    const ada = { rowId: 'ada', cells: { name: 'Ada', rsvp: 'Yes' } };
    const grace = { rowId: 'grace', cells: { name: 'Grace', rsvp: 'No' } };

    const shown = optimisticRows(
      [ada, grace],
      [{ kind: 'cell', rowId: 'grace', columnId: 'rsvp', value: 'Yes' }]
    );

    expect(shown).toEqual([
      { rowId: 'ada', cells: { name: 'Ada', rsvp: 'Yes' } },
      { rowId: 'grace', cells: { name: 'Grace', rsvp: 'Yes' } },
    ]);
    // The grid redraws a row whose object changed; Ada's must not.
    expect(shown[0]).toBe(ada);
  });
});

describe('percentage cells', () => {
  it('shows the stored fraction as a percent', () => {
    const share: DatabaseViewColumn = {
      id: 'share',
      name: 'Share',
      dataType: 'NUMBER',
      percentage: true,
      isMultiSelect: false,
      options: [],
      writable: true,
    };
    expect(formatCellValue(share, 0.25)).toBe('25%');
    expect(formatCellValue(share, 0.5)).toBe('50%');
    expect(formatCellValue(share, null)).toBe('');
  });
});

describe('date-range cells', () => {
  it('shows the days a range spans, compactly', () => {
    // Intl sets the dash between thin spaces.
    const trip: DatabaseViewColumn = {
      id: 'trip',
      name: 'Trip',
      dataType: 'DATE_RANGE',
      isMultiSelect: false,
      options: [],
      writable: true,
    };
    expect(
      formatCellValue(trip, '2026-03-01T00:00:00.000Z/2026-03-05T00:00:00.000Z')
    ).toBe('Mar 1\u2009–\u20095, 2026');
    expect(
      formatCellValue(trip, '2026-12-30T00:00:00.000Z/2027-01-02T00:00:00.000Z')
    ).toBe('Dec 30, 2026\u2009–\u2009Jan 2, 2027');
  });
});
