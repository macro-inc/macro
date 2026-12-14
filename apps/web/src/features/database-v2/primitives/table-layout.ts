/** How the v2 table lays out a view: which columns it draws, in what order, which stay pinned, and how its rows look. */

import type { RowHeight } from '@service-storage/generated/schemas/rowHeight';
import type { ViewDisplay } from '@service-storage/generated/schemas/viewDisplay';
import type { ViewLayout } from '@service-storage/generated/schemas/viewLayout';
import type { DatabaseViewColumn } from '../../database/core/database-view';
import { type LayoutColumn, layoutColumns } from '../../database/core/views';

/**
 * The look a view gets when its display settings say nothing, from the
 * design's Round 10 baseline: column lines, no stripes. The medium and tall
 * sizes are placeholders until the frames give them.
 */
export const TABLE_DISPLAY = {
  /** Each row height's minimum row size, in px. */
  rowHeight: { compact: 40, medium: 52, tall: 64 } satisfies Record<
    RowHeight,
    number
  >,
  /** Whether rows are striped when the view doesn't say. */
  stripes: false,
} as const;

/** The row-number column, before every data column. */
export const ROW_NUMBER_WIDTH = '2.75rem';

/** A drawn column: its layout entry and its CSS track width. */
export type TableColumn = LayoutColumn & { track: string };

export type TableColumns = {
  /** Every shown column, in order: the pinned ones first. */
  shown: TableColumn[];
  /** How many of `shown` stay at the left while the rest scroll. */
  pinned: number;
};

/** A column's width: the stored one, or the default for its place. */
function columnTrack(width: number | null, index: number): string {
  if (width !== null) return `${width}px`;
  return index === 0
    ? 'min(var(--database-title-column-width, 18rem), max(9rem, calc(100cqw - 11.5rem)))'
    : '12rem';
}

/**
 * The columns a table view draws: the layout's order without the hidden
 * ones. The pinned count covers shown columns only, so hiding a pinned
 * column pins the next one in its place.
 */
export function tableColumns(
  layout: ViewLayout,
  display: ViewDisplay | null | undefined,
  columns: readonly DatabaseViewColumn[]
): TableColumns {
  const hidden = new Set(display?.hiddenColumns ?? []);
  const shown = layoutColumns(layout, columns)
    .filter((entry) => !hidden.has(entry.column.id))
    .map((entry, index) => ({
      ...entry,
      track: columnTrack(entry.width, index),
    }));
  return {
    shown,
    pinned: Math.min(Math.max(display?.pinnedColumns ?? 0, 0), shown.length),
  };
}

/** How far from the table's left edge a pinned column sticks. */
export function pinnedOffset(shown: readonly TableColumn[], index: number) {
  const before = shown.slice(0, index).map((column) => column.track);
  return before.length
    ? `calc(${[ROW_NUMBER_WIDTH, ...before].join(' + ')})`
    : ROW_NUMBER_WIDTH;
}

/** Row size and striping, with the defaults filled in. */
export function tableLook(display: ViewDisplay | null | undefined) {
  return {
    rowHeight: TABLE_DISPLAY.rowHeight[display?.rowHeight ?? 'compact'],
    stripes: display?.stripes ?? TABLE_DISPLAY.stripes,
  };
}
