import type { TreeRow } from './rows';

/**
 * `rows` without the rows nested under a collapsed row, at any depth.
 * `isCollapsed` gets each ancestor's id and depth (0 at the top).
 */
export function visibleTreeRows<Row extends Pick<TreeRow, 'ancestorIds'>>(
  rows: readonly Row[],
  isCollapsed: (id: string, depth: number) => boolean
): Row[] {
  return rows.filter(
    (row) => !row.ancestorIds.some((id, depth) => isCollapsed(id, depth))
  );
}
