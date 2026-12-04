/**
 * A chart's data sheet as the Edit Data grid sees it: the ranges the chart
 * reads (series in rows or in columns), how they follow the grid's edits,
 * and the cell edits a `setChartCells` op carries back to the workbook.
 */

import type {
  ChartCellEdit,
  ChartCellValue,
  ChartDataRanges,
  ChartSeriesRange,
} from '@core/pptx-engine/types';
import {
  formatCellAddress,
  parseCellAddress,
} from '@macro-inc/spreadsheet/spreadsheet-document';
import { match } from 'ts-pattern';

/** A block of cells, 0-based and inclusive. */
export interface Bounds {
  top: number;
  left: number;
  bottom: number;
  right: number;
}

/** Whether each series is one row of the sheet or one column. */
export type ChartAxis = 'rows' | 'columns';

/** `B2:L2` (or `B2`) as bounds. */
export function rangeBounds(a1: string): Bounds | undefined {
  const [start, end = start] = a1.trim().toUpperCase().split(':');
  const a = parseCellAddress(start ?? '');
  const b = parseCellAddress(end ?? '');
  if (!a || !b) return;
  return {
    top: Math.min(a.row, b.row),
    left: Math.min(a.column, b.column),
    bottom: Math.max(a.row, b.row),
    right: Math.max(a.column, b.column),
  };
}

/** Bounds as `B2:L2`, or `B2` for one cell. */
export function boundsA1(b: Bounds): string {
  const start = formatCellAddress(b.top, b.left);
  const end = formatCellAddress(b.bottom, b.right);
  return start === end ? start : `${start}:${end}`;
}

/** The axis the data runs along: from the first series with two values,
 * else from where its name sits, else columns (PowerPoint's default). */
export function chartAxis(ranges: ChartDataRanges): ChartAxis {
  for (const series of ranges.series) {
    const b = rangeBounds(series.values);
    if (b && b.left !== b.right) return 'rows';
    if (b && b.top !== b.bottom) return 'columns';
  }
  const first = ranges.series[0];
  const values = first && rangeBounds(first.values);
  const name = first?.name ? rangeBounds(first.name) : undefined;
  if (values && name && name.top === values.top && name.left < values.left)
    return 'rows';
  return 'columns';
}

/** Every range of the chart with its role, for outlining in the grid. */
export function chartRangeRoles(
  ranges: ChartDataRanges
): { bounds: Bounds; role: 'categories' | 'name' | 'values' }[] {
  const out: { bounds: Bounds; role: 'categories' | 'name' | 'values' }[] = [];
  const categories = ranges.categories && rangeBounds(ranges.categories);
  if (categories) out.push({ bounds: categories, role: 'categories' });
  for (const series of ranges.series) {
    const name = series.name && rangeBounds(series.name);
    if (name) out.push({ bounds: name, role: 'name' });
    const values = rangeBounds(series.values);
    if (values) out.push({ bounds: values, role: 'values' });
  }
  return out;
}

/** Grows or shrinks a series' line (along the categories) to `count` cells. */
function resizeLine(b: Bounds, axis: ChartAxis, count: number): Bounds {
  return axis === 'rows'
    ? { ...b, right: b.left + count - 1 }
    : { ...b, bottom: b.top + count - 1 };
}

/** How many categories the chart has. */
function categoryCount(ranges: ChartDataRanges, axis: ChartAxis): number {
  const b =
    (ranges.categories && rangeBounds(ranges.categories)) ||
    (ranges.series[0] && rangeBounds(ranges.series[0].values));
  if (!b) return 0;
  return axis === 'rows' ? b.right - b.left + 1 : b.bottom - b.top + 1;
}

/**
 * The ranges after a cell was written, as PowerPoint's data table grows:
 * a cell just past the last category extends every series by one, and a
 * name or value in the lane just past the last series adds a series.
 */
export function growRanges(
  ranges: ChartDataRanges,
  cell: { row: number; column: number }
): ChartDataRanges {
  const axis = chartAxis(ranges);
  const count = categoryCount(ranges, axis);
  const values = ranges.series
    .map((s) => rangeBounds(s.values))
    .filter((b): b is Bounds => !!b);
  const firstValues = values[0];
  if (!firstValues || count === 0) return ranges;
  const along = axis === 'rows' ? cell.column : cell.row;
  const lane = axis === 'rows' ? cell.row : cell.column;
  const lanes = values.map((b) => (axis === 'rows' ? b.top : b.left));
  const grid: GrowFrame = { ranges, axis, count, firstValues, lanes };
  return (
    growAlong(grid, along, lane) ?? growAcross(grid, along, lane) ?? ranges
  );
}

/** What growing the chart's ranges works from. */
interface GrowFrame {
  ranges: ChartDataRanges;
  axis: ChartAxis;
  count: number;
  firstValues: Bounds;
  /** The row (series in rows) or column of each series. */
  lanes: number[];
}

/** One more category: a cell right after the line's end, in a series' lane
 * or the categories'. */
function growAlong(
  { ranges, axis, count, firstValues, lanes }: GrowFrame,
  along: number,
  lane: number
): ChartDataRanges | undefined {
  const categories = ranges.categories
    ? rangeBounds(ranges.categories)
    : undefined;
  const nextAlong =
    axis === 'rows' ? firstValues.right + 1 : firstValues.bottom + 1;
  const categoryLane =
    categories && (axis === 'rows' ? categories.top : categories.left);
  if (along !== nextAlong || !(lanes.includes(lane) || lane === categoryLane))
    return;
  return {
    categories: categories && boundsA1(resizeLine(categories, axis, count + 1)),
    series: ranges.series.map((s) => {
      const b = rangeBounds(s.values);
      return b ? { ...s, values: boundsA1(resizeLine(b, axis, count + 1)) } : s;
    }),
  };
}

/** One more series: the lane just after the last one, within the data's
 * span (or at the last name's place). */
function growAcross(
  { ranges, axis, count, firstValues, lanes }: GrowFrame,
  along: number,
  lane: number
): ChartDataRanges | undefined {
  const start = axis === 'rows' ? firstValues.left : firstValues.top;
  const last = ranges.series[ranges.series.length - 1];
  const lastName = last?.name ? rangeBounds(last.name) : undefined;
  const nameAlong =
    lastName && (axis === 'rows' ? lastName.left : lastName.top);
  const inSpan =
    (along >= start && along <= start + count - 1) || along === nameAlong;
  if (lane !== Math.max(...lanes) + 1 || !inSpan) return;
  const place = (b: Bounds): Bounds =>
    axis === 'rows'
      ? { ...b, top: lane, bottom: lane }
      : { ...b, left: lane, right: lane };
  const series: ChartSeriesRange = {
    ...(lastName ? { name: boundsA1(place(lastName)) } : {}),
    values: boundsA1(place(resizeLine(firstValues, axis, count))),
  };
  return { ...ranges, series: [...ranges.series, series] };
}

/** A row or column inserted into or deleted from the sheet. */
export interface AxisChange {
  axis: 'row' | 'column';
  index: number;
  count: number;
  kind: 'insert' | 'delete';
}

/** Moves one block for an axis change; `undefined` when it is deleted whole. */
function shiftBounds(b: Bounds, change: AxisChange): Bounds | undefined {
  const [lo, hi] =
    change.axis === 'row' ? [b.top, b.bottom] : [b.left, b.right];
  const { index, count } = change;
  const [nextLo, nextHi] = match(change.kind)
    .with('insert', () => [
      lo >= index ? lo + count : lo,
      hi >= index ? hi + count : hi,
    ])
    .with('delete', () => {
      const end = index + count - 1;
      const keep = (p: number) =>
        p < index ? p : p > end ? p - count : undefined;
      const a = keep(lo) ?? index;
      const z = keep(hi) ?? index - 1;
      return [a, z];
    })
    .exhaustive();
  if (nextHi < nextLo) return;
  return change.axis === 'row'
    ? { ...b, top: nextLo, bottom: nextHi }
    : { ...b, left: nextLo, right: nextHi };
}

/**
 * The ranges after rows or columns were inserted or deleted, as Excel moves
 * references: a deleted series goes, a deleted category shortens every
 * series. `undefined` when no series is left.
 */
export function shiftRanges(
  ranges: ChartDataRanges,
  change: AxisChange
): ChartDataRanges | undefined {
  const categories = ranges.categories
    ? rangeBounds(ranges.categories)
    : undefined;
  const nextCategories = categories && shiftBounds(categories, change);
  if (categories && !nextCategories) return;
  const series: ChartSeriesRange[] = [];
  for (const s of ranges.series) {
    const values = rangeBounds(s.values);
    const nextValues = values && shiftBounds(values, change);
    if (!nextValues) continue;
    const name = s.name ? rangeBounds(s.name) : undefined;
    const nextName = name && shiftBounds(name, change);
    series.push({
      ...(nextName ? { name: boundsA1(nextName) } : {}),
      values: boundsA1(nextValues),
    });
  }
  if (series.length === 0) return;
  return {
    ...(nextCategories ? { categories: boundsA1(nextCategories) } : {}),
    series,
  };
}

/** One cell as the grid holds it: its source text and calculated result. */
export interface SheetCell {
  /** Source text: a literal, or a formula starting with `=`. */
  source: string;
  /** The calculated display text. */
  display?: string;
  /** The calculated number, for numbers and numeric results. */
  number?: number;
  /** The calculated error (`#DIV/0!`). */
  error?: string;
}

/** A cell as `setChartCells` writes it. */
export function chartCellValue(cell: SheetCell | undefined): ChartCellValue {
  const source = cell?.source ?? '';
  if (source === '') return { type: 'empty' };
  if (source.startsWith('=')) {
    const result = cell?.error
      ? { type: 'error' as const, code: cell.error }
      : cell?.number !== undefined
        ? { type: 'number' as const, value: cell.number }
        : cell?.display
          ? { type: 'text' as const, text: cell.display }
          : { type: 'empty' as const };
    return { type: 'formula', formula: source.slice(1), result };
  }
  if (source.startsWith("'")) return { type: 'text', text: source.slice(1) };
  if (cell?.number !== undefined && Number.isFinite(cell.number))
    return { type: 'number', value: cell.number };
  return { type: 'text', text: source };
}

function sameValue(a: ChartCellValue, b: ChartCellValue): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/**
 * The cells that differ between two states of the sheet, as
 * `setChartCells` edits: changed sources and changed formula results.
 */
export function chartCellEdits(
  before: Record<string, SheetCell>,
  after: Record<string, SheetCell>
): ChartCellEdit[] {
  const addresses = new Set([...Object.keys(before), ...Object.keys(after)]);
  const edits: ChartCellEdit[] = [];
  for (const cell of addresses) {
    const value = chartCellValue(after[cell]);
    if (!sameValue(chartCellValue(before[cell]), value))
      edits.push({ cell, value });
  }
  return edits.sort((a, b) => compareAddresses(a.cell, b.cell));
}

function compareAddresses(a: string, b: string): number {
  const pa = parseCellAddress(a);
  const pb = parseCellAddress(b);
  if (!pa || !pb) return a.localeCompare(b);
  return pa.row - pb.row || pa.column - pb.column;
}

/**
 * The ranges after a change to the sheet: they grow only for cells whose
 * source was typed or pasted, never for formula results that changed with
 * them (a totals row under the data must not become a series).
 */
export function rangesAfterChange(
  ranges: ChartDataRanges,
  before: Record<string, SheetCell>,
  after: Record<string, SheetCell>
): ChartDataRanges {
  let next = ranges;
  for (const [address, cell] of Object.entries(after)) {
    if (!cell.source || before[address]?.source === cell.source) continue;
    const at = parseCellAddress(address);
    if (at) next = growRanges(next, at);
  }
  return next;
}

export function sameRanges(a: ChartDataRanges, b: ChartDataRanges): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
