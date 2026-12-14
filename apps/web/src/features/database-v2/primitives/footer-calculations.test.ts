import { describe, expect, it } from 'vitest';
import type { DatabaseViewColumn } from '../../database/core/database-view';
import type { DatabaseRow } from '../../database/core/table';
import {
  calculationFigure,
  calculationOptions,
  recordCount,
  shownCalculation,
  withCalculation,
} from './footer-calculations';

const column = (
  id: string,
  dataType: DatabaseViewColumn['dataType'],
  extra: Partial<DatabaseViewColumn> = {}
): DatabaseViewColumn => ({
  id,
  name: id,
  dataType,
  isMultiSelect: false,
  options: [],
  writable: true,
  ...extra,
});

const NAME = column('name', 'STRING');
const ESTIMATE = column('estimate', 'NUMBER');
const DONE = column('done', 'BOOLEAN');
const COLUMNS = [NAME, ESTIMATE, DONE];

const rows = (cells: DatabaseRow['cells'][]): DatabaseRow[] =>
  cells.map((row, index) => ({ rowId: `row-${index}`, cells: row }));

const values = (target: DatabaseViewColumn) =>
  calculationOptions(target).map((option) => option.value);

describe('calculationOptions', () => {
  it('offers a checkbox only None and the four checked calculations', () => {
    expect(values(DONE)).toEqual([
      'none',
      'countChecked',
      'countUnchecked',
      'percentChecked',
      'percentUnchecked',
    ]);
  });

  it('offers arithmetic on plain numbers only', () => {
    expect(values(ESTIMATE)).toContain('average');
    expect(values(NAME)).toEqual(['none', 'count', 'unique']);
    expect(values(column('tags', 'NUMBER', { isMultiSelect: true }))).toEqual([
      'none',
      'count',
      'unique',
    ]);
  });
});

describe('shownCalculation', () => {
  it('sums number columns until the view saves its calculations', () => {
    expect(shownCalculation(null, ESTIMATE).value).toBe('sum');
    expect(shownCalculation(null, NAME).value).toBe('none');
    expect(shownCalculation({ calculations: [] }, ESTIMATE).value).toBe('none');
  });

  it('shows the saved calculation, and nothing the column no longer offers', () => {
    const display = {
      calculations: [
        { column: 'done', calculation: 'percentChecked' as const },
        { column: 'name', calculation: 'sum' as const },
      ],
    };
    expect(shownCalculation(display, DONE).value).toBe('percentChecked');
    expect(shownCalculation(display, NAME).value).toBe('none');
  });
});

describe('withCalculation', () => {
  it('keeps the default sums when the first choice is saved', () => {
    expect(
      withCalculation({ stripes: true }, COLUMNS, 'done', 'countChecked')
    ).toEqual({
      stripes: true,
      calculations: [
        { column: 'estimate', calculation: 'sum' },
        { column: 'done', calculation: 'countChecked' },
      ],
    });
  });

  it('removes a column set back to None and drops deleted columns', () => {
    const display = {
      calculations: [
        { column: 'estimate', calculation: 'max' as const },
        { column: 'gone', calculation: 'count' as const },
      ],
    };
    expect(withCalculation(display, COLUMNS, 'estimate', 'none')).toEqual({
      calculations: [],
    });
  });
});

describe('calculationFigure', () => {
  const checks = rows(
    [1, 0, null, 1, '', 1, 0, null, 0].map((done) => ({ done }))
  );

  it('reads checkbox calculations over every record in view', () => {
    expect(calculationFigure(DONE, checks, 'countChecked')).toBe('3');
    expect(calculationFigure(DONE, checks, 'countUnchecked')).toBe('6');
    expect(calculationFigure(DONE, checks, 'percentChecked')).toBe('33%');
    expect(calculationFigure(DONE, checks, 'percentUnchecked')).toBe('67%');
    expect(calculationFigure(DONE, [], 'percentChecked')).toBe('—');
  });

  it('says there is no figure instead of a zero', () => {
    const blank = rows([{ estimate: null }, { estimate: '' }]);
    expect(calculationFigure(ESTIMATE, blank, 'sum')).toBe('—');
    expect(calculationFigure(ESTIMATE, rows([{ estimate: 0 }]), 'sum')).toBe(
      '0'
    );
  });

  it('keeps each currency apart', () => {
    const revenue = column('revenue', 'NUMBER', {
      currencyColumnId: 'currency',
    });
    const deals = rows([
      { revenue: 100, currency: 'USD' },
      { revenue: 200, currency: 'EUR' },
      { revenue: 50, currency: 'USD' },
    ]);
    expect(calculationFigure(revenue, deals, 'sum')).toMatch(
      /^EUR 200, USD 150$/
    );
    expect(calculationFigure(revenue, deals, 'count')).toBe('3');
  });
});

describe('recordCount', () => {
  it('scopes the count to loaded records until the final page', () => {
    expect(recordCount(2, true)).toEqual({
      figure: '2',
      words: 'records loaded',
    });
    expect(recordCount(2, false).words).toBe('records in view');
    expect(recordCount(1, false).words).toBe('record in view');
  });
});
