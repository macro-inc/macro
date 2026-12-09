import type { TreeRow } from './rows';

/** `rows` without the rows nested under a collapsed row, at any depth. */
export function visibleTreeRows<Row extends Pick<TreeRow, 'ancestorIds'>>(
  rows: readonly Row[],
  isCollapsed: (id: string) => boolean
): Row[] {
  return rows.filter((row) => !row.ancestorIds.some(isCollapsed));
}
