import { describe, expect, it } from 'vitest';
import { ghostRows, tableEnd } from './table-end';

const table = {
  loaded: true,
  columns: 3,
  rows: 4,
  hasMore: false,
  filters: 0,
};

describe('tableEnd', () => {
  it('says nothing while the rows load or more pages remain', () => {
    expect(tableEnd({ ...table, loaded: false, rows: 0 }).kind).toBe('none');
    expect(tableEnd({ ...table, hasMore: true }).kind).toBe('none');
    expect(tableEnd({ ...table, rows: 0, hasMore: true }).kind).toBe('none');
  });

  it('tells an empty table from a view whose filters hide every record', () => {
    expect(tableEnd({ ...table, rows: 0 })).toEqual({ kind: 'empty' });
    expect(tableEnd({ ...table, rows: 0, filters: 2 })).toEqual({
      kind: 'no-results',
      filters: 2,
    });
  });

  it('asks for a column before records', () => {
    expect(tableEnd({ ...table, columns: 0, rows: 0 }).kind).toBe('no-columns');
  });

  it('ends the last page with what the filters hide', () => {
    expect(tableEnd({ ...table, filters: 1 })).toEqual({
      kind: 'end',
      filters: 1,
    });
  });
});

describe('ghostRows', () => {
  it('shrinks the visual, then drops it, as the rows fill the table', () => {
    expect(ghostRows(600)).toBe('full');
    expect(ghostRows(250)).toBe('small');
    expect(ghostRows(120)).toBeNull();
  });
});
