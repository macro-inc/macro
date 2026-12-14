/** What the v2 table draws below its last row: the end block, the empty table or no results. */

/** What sits below a table's rows. */
export type TableEnd =
  /** Nothing yet: the rows are loading or more pages remain. */
  | { kind: 'none' }
  /** The table has no columns to draw rows in. */
  | { kind: 'no-columns' }
  /** The table has no records. */
  | { kind: 'empty' }
  /** The view's filters hide every record. */
  | { kind: 'no-results'; filters: number }
  /** The end block after the last row; `filters` says what hides the rest. */
  | { kind: 'end'; filters: number };

export function tableEnd(table: {
  /** Whether the first page of rows has loaded. */
  loaded: boolean;
  columns: number;
  rows: number;
  hasMore: boolean;
  /** How many filter conditions the view has. */
  filters: number;
}): TableEnd {
  if (!table.loaded) return { kind: 'none' };
  if (table.columns === 0) return { kind: 'no-columns' };
  if (table.rows === 0 && table.hasMore) return { kind: 'none' };
  if (table.rows === 0)
    return table.filters > 0
      ? { kind: 'no-results', filters: table.filters }
      : { kind: 'empty' };
  if (table.hasMore) return { kind: 'none' };
  return { kind: 'end', filters: table.filters };
}

/** The ghost rows' heights, in px, from the design's notes. */
export const GHOST_ROWS_HEIGHT = { full: 146, small: 92 } as const;
/** About how tall the heading, helper line and buttons stand, with their padding. */
const BLOCK_HEIGHT = 140;

/**
 * Which ghost rows fit above the block in `space` px left below the rows:
 * the full stack, the small one, or none once the rows fill the table.
 */
export function ghostRows(
  space: number
): keyof typeof GHOST_ROWS_HEIGHT | null {
  if (space >= GHOST_ROWS_HEIGHT.full + BLOCK_HEIGHT) return 'full';
  if (space >= GHOST_ROWS_HEIGHT.small + BLOCK_HEIGHT) return 'small';
  return null;
}
