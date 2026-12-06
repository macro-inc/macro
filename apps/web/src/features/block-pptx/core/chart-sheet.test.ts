import type { ChartDataRanges } from '@core/pptx-engine/types';
import { describe, expect, it } from 'vitest';
import {
  chartAxis,
  chartCellEdits,
  chartCellValue,
  chartRangeRoles,
  growRanges,
  rangeBounds,
  rangesAfterChange,
  shiftRanges,
} from './chart-sheet';

// Series in rows: categories across row 1, one series per row.
const ROWS: ChartDataRanges = {
  categories: 'B1:E1',
  series: [
    { name: 'A2', values: 'B2:E2' },
    { name: 'A3', values: 'B3:E3' },
  ],
};

// Series in columns, as PowerPoint inserts new charts.
const COLUMNS: ChartDataRanges = {
  categories: 'A2:A4',
  series: [
    { name: 'B1', values: 'B2:B4' },
    { name: 'C1', values: 'C2:C4' },
  ],
};

describe('chart ranges', () => {
  it('reads ranges and the axis the data runs along', () => {
    expect(rangeBounds('B2:L2')).toEqual({
      top: 1,
      left: 1,
      bottom: 1,
      right: 11,
    });
    expect(rangeBounds('c9:a2')).toEqual({
      top: 1,
      left: 0,
      bottom: 8,
      right: 2,
    });
    expect(rangeBounds('nope')).toBeUndefined();
    expect(chartAxis(ROWS)).toBe('rows');
    expect(chartAxis(COLUMNS)).toBe('columns');
    expect(
      chartAxis({ categories: 'B1', series: [{ name: 'A2', values: 'B2' }] })
    ).toBe('rows');
  });

  it('grows with a cell written just past the data', () => {
    // A value after the last category extends every series.
    expect(growRanges(ROWS, { row: 1, column: 5 })).toEqual({
      categories: 'B1:F1',
      series: [
        { name: 'A2', values: 'B2:F2' },
        { name: 'A3', values: 'B3:F3' },
      ],
    });
    // A name under the last series adds one.
    expect(growRanges(ROWS, { row: 3, column: 0 }).series[2]).toEqual({
      name: 'A4',
      values: 'B4:E4',
    });
    expect(growRanges(COLUMNS, { row: 4, column: 0 }).categories).toBe('A2:A5');
    expect(growRanges(COLUMNS, { row: 2, column: 3 }).series[2]).toEqual({
      name: 'D1',
      values: 'D2:D4',
    });
    // Anywhere else changes nothing.
    expect(growRanges(ROWS, { row: 7, column: 7 })).toBe(ROWS);
    expect(growRanges(ROWS, { row: 1, column: 2 })).toBe(ROWS);
  });

  it('grows for typed cells only, never for recalculated results', () => {
    // C2 typed; the totals in C4 (a formula under the data) recalculate.
    const before = {
      C2: { source: '', number: undefined },
      C4: { source: '=SUM(C2:C3)', number: 1.4 },
    };
    const after = {
      C2: { source: '3', number: 3 },
      C4: { source: '=SUM(C2:C3)', number: 4.4 },
    };
    expect(rangesAfterChange(ROWS, before, after)).toBe(ROWS);
    // A name typed in A4 is a new series.
    expect(
      rangesAfterChange(ROWS, after, { ...after, A4: { source: 'Total' } })
        .series
    ).toHaveLength(3);
  });

  it('carries scatter x values and bubble sizes with their series', () => {
    // A scatter chart in columns: shared x in A, series in B and C.
    const scatter: ChartDataRanges = {
      series: [
        { name: 'B1', x: 'A2:A4', values: 'B2:B4' },
        { name: 'C1', x: 'A2:A4', values: 'C2:C4' },
      ],
    };
    expect(chartRangeRoles(scatter).filter((r) => r.role === 'x')).toHaveLength(
      1
    );
    expect(growRanges(scatter, { row: 4, column: 1 }).series[0]).toEqual({
      name: 'B1',
      x: 'A2:A5',
      values: 'B2:B5',
    });
    // A new series shares the x column.
    expect(growRanges(scatter, { row: 0, column: 3 }).series[2]).toEqual({
      name: 'D1',
      values: 'D2:D4',
      x: 'A2:A4',
    });
    // x values running across grow across while the values grow down.
    const across: ChartDataRanges = {
      series: [{ x: 'D2:F2', values: 'B2:B4' }],
    };
    expect(growRanges(across, { row: 4, column: 1 }).series[0]).toEqual({
      x: 'D2:G2',
      values: 'B2:B5',
    });
    // Editing x values in the lane after the last series adds none.
    const xAfter: ChartDataRanges = {
      series: [{ name: 'B1', x: 'C2:C4', values: 'B2:B4' }],
    };
    expect(growRanges(xAfter, { row: 2, column: 2 })).toBe(xAfter);
    // A bubble series needs its sizes' lane too: no series by typing.
    const bubble: ChartDataRanges = {
      series: [{ name: 'B1', x: 'A2:A4', values: 'B2:B4', sizes: 'C2:C4' }],
    };
    expect(growRanges(bubble, { row: 0, column: 2 })).toBe(bubble);
    expect(
      shiftRanges(bubble, { axis: 'row', index: 0, count: 1, kind: 'insert' })
        ?.series[0]
    ).toEqual({ name: 'B2', values: 'B3:B5', x: 'A3:A5', sizes: 'C3:C5' });
  });

  it('keeps each series its chart series when an earlier one is deleted', () => {
    const numbered: ChartDataRanges = {
      categories: 'A2:A3',
      series: [
        { name: 'B1', values: 'B2:B3', series: 0 },
        { name: 'C1', values: 'C2:C3', series: 1 },
      ],
    };
    expect(
      shiftRanges(numbered, {
        axis: 'column',
        index: 1,
        count: 1,
        kind: 'delete',
      })?.series
    ).toEqual([{ name: 'B1', values: 'B2:B3', series: 1 }]);
  });

  it('follows inserted and deleted rows and columns', () => {
    // Deleting the first series' row drops it and moves the rest up.
    expect(
      shiftRanges(ROWS, { axis: 'row', index: 1, count: 1, kind: 'delete' })
    ).toEqual({
      categories: 'B1:E1',
      series: [{ name: 'A2', values: 'B2:E2' }],
    });
    // Deleting a category column shortens every series.
    expect(
      shiftRanges(ROWS, {
        axis: 'column',
        index: 2,
        count: 1,
        kind: 'delete',
      })
    ).toEqual({
      categories: 'B1:D1',
      series: [
        { name: 'A2', values: 'B2:D2' },
        { name: 'A3', values: 'B3:D3' },
      ],
    });
    // Inserting inside the data widens it; before it, moves it.
    expect(
      shiftRanges(COLUMNS, { axis: 'row', index: 2, count: 2, kind: 'insert' })
        ?.categories
    ).toBe('A2:A6');
    expect(
      shiftRanges(COLUMNS, {
        axis: 'column',
        index: 0,
        count: 1,
        kind: 'insert',
      })
    ).toEqual({
      categories: 'B2:B4',
      series: [
        { name: 'C1', values: 'C2:C4' },
        { name: 'D1', values: 'D2:D4' },
      ],
    });
    // Deleting every series leaves no chart.
    expect(
      shiftRanges(ROWS, { axis: 'row', index: 1, count: 2, kind: 'delete' })
    ).toBeUndefined();
  });
});

describe('chart cell edits', () => {
  it('writes sources as numbers, text, and formulas with results', () => {
    expect(chartCellValue(undefined)).toEqual({ type: 'empty' });
    expect(chartCellValue({ source: '1.5', number: 1.5 })).toEqual({
      type: 'number',
      value: 1.5,
    });
    expect(chartCellValue({ source: 'Q1', display: 'Q1' })).toEqual({
      type: 'text',
      text: 'Q1',
    });
    expect(chartCellValue({ source: "'2013", number: 2013 })).toEqual({
      type: 'text',
      text: '2013',
    });
    expect(
      chartCellValue({ source: '=6.288-C2', number: 5.788, display: '5.79' })
    ).toEqual({
      type: 'formula',
      formula: '6.288-C2',
      result: { type: 'number', value: 5.788 },
    });
    expect(chartCellValue({ source: '=1/0', error: '#DIV/0!' })).toEqual({
      type: 'formula',
      formula: '1/0',
      result: { type: 'error', code: '#DIV/0!' },
    });
  });

  it('sends only what changed, results of dependent formulas included', () => {
    const before = {
      C2: { source: '0.455', number: 0.455 },
      C3: { source: '=6.288-C2', number: 5.833 },
      A2: { source: 'Graph information' },
    };
    const after = {
      C2: { source: '0.5', number: 0.5 },
      C3: { source: '=6.288-C2', number: 5.788 },
      A2: { source: 'Graph information' },
      F1: { source: '2013', number: 2013 },
    };
    expect(chartCellEdits(before, after)).toEqual([
      { cell: 'F1', value: { type: 'number', value: 2013 } },
      { cell: 'C2', value: { type: 'number', value: 0.5 } },
      {
        cell: 'C3',
        value: {
          type: 'formula',
          formula: '6.288-C2',
          result: { type: 'number', value: 5.788 },
        },
      },
    ]);
    expect(chartCellEdits(after, { ...after, F1: { source: '' } })).toEqual([
      { cell: 'F1', value: { type: 'empty' } },
    ]);
  });
});
