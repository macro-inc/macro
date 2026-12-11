import type { TreeRow } from './rows';

/**
 * The index after the last row nested under the row at `index` in `rows`
 * (depth first): where the row's subtree ends. `index + 1` for a row with
 * nothing under it.
 */
export function subtreeEndIndex(
  rows: readonly Pick<TreeRow, 'depth'>[],
  index: number
): number {
  let end = index + 1;
  while (end < rows.length && rows[end].depth > rows[index].depth) end++;
  return end;
}
