import type { TreeRow } from './rows';

/** The thread lines one row of a tree list draws. */
export type TreeRowRails = {
  /**
   * One entry per row this row is nested under, outermost first: whether
   * that row's rail runs on below this row, to a later child of it. The last
   * entry is the parent's rail, which also bends into this row.
   */
  ancestorRails: boolean[];
  /** The row's own rail starts under it: the next row is its first child. */
  startsRail: boolean;
};

/**
 * The thread lines of each of `rows`: the rows a list shows, depth first.
 * A row hidden under a collapsed row is not in `rows`, so a collapsed row
 * starts no rail.
 *
 * Only depths are read. In depth-first order, a later row at one depth with
 * no shallower row in between has the same parent.
 */
export function treeRowRails(
  rows: readonly Pick<TreeRow, 'depth'>[]
): TreeRowRails[] {
  const rails: TreeRowRails[] = [];
  // Walking up from the last row: whether a row at each depth comes later
  // with no shallower row in between.
  let laterAtDepth: boolean[] = [];
  let depthBelow = 0;
  for (const { depth } of rows.toReversed()) {
    rails.push({
      ancestorRails: Array.from(
        { length: depth },
        (_, ancestorDepth) => laterAtDepth[ancestorDepth + 1] === true
      ),
      startsRail: depthBelow > depth,
    });
    laterAtDepth = laterAtDepth.slice(0, depth);
    laterAtDepth[depth] = true;
    depthBelow = depth;
  }
  return rails.reverse();
}
