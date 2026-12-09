/** One row of a tree listed depth first: a node's id and where it sits. */
export type TreeRow = {
  id: string;
  /** 0 for a top-level row. */
  depth: number;
  /** Rows nested directly under this one. */
  childCount: number;
  /** Rows this row is nested under, nearest last. */
  ancestorIds: string[];
  /** The node has a parent that is not one of the tree's nodes. */
  detachedParentId?: string;
};

/** The ids whose parent chain leads back to themselves. */
function idsInParentLoop(
  parentIds: ReadonlyMap<string, string | undefined>
): Set<string> {
  const looping = new Set<string>();
  const walked = new Set<string>();
  for (const start of parentIds.keys()) {
    const path: string[] = [];
    const onPath = new Set<string>();
    let current: string | undefined = start;
    while (
      current !== undefined &&
      !walked.has(current) &&
      !onPath.has(current)
    ) {
      path.push(current);
      onPath.add(current);
      current = parentIds.get(current);
    }
    if (current !== undefined && onPath.has(current)) {
      for (const id of path.slice(path.indexOf(current))) looping.add(id);
    }
    for (const id of path) walked.add(id);
  }
  return looping;
}

/**
 * A tree as rows, depth first. `ids` are the tree's nodes and `parentOf`
 * gives a node's parent. A node nests under its parent only when the parent
 * is in `ids` too; top-level rows and siblings keep the order of `ids`. A
 * node in a parent loop is a top-level row, and an id that repeats in `ids`
 * counts once, so every node appears once.
 */
export function treeRows(
  ids: Iterable<string>,
  parentOf: (id: string) => string | undefined
): TreeRow[] {
  const parentIds = new Map<string, string | undefined>();
  for (const id of ids) {
    if (!parentIds.has(id)) parentIds.set(id, parentOf(id));
  }
  const listedParentIds = new Map<string, string | undefined>();
  for (const [id, parentId] of parentIds) {
    listedParentIds.set(
      id,
      parentId !== undefined && parentIds.has(parentId) ? parentId : undefined
    );
  }
  const looping = idsInParentLoop(listedParentIds);

  const childIdsById = new Map<string, string[]>();
  const topLevelIds: string[] = [];
  for (const [id, parentId] of listedParentIds) {
    if (parentId === undefined || looping.has(id)) {
      topLevelIds.push(id);
      continue;
    }
    const siblingIds = childIdsById.get(parentId);
    if (siblingIds) siblingIds.push(id);
    else childIdsById.set(parentId, [id]);
  }

  // An explicit stack: nothing limits the depth, so recursion could overflow
  // on a long chain.
  const rows: TreeRow[] = [];
  const pending = topLevelIds
    .map((id) => ({ id, ancestorIds: [] as string[] }))
    .reverse();
  for (let next = pending.pop(); next; next = pending.pop()) {
    const { id, ancestorIds } = next;
    const childIds = childIdsById.get(id) ?? [];
    const storedParentId = parentIds.get(id);
    rows.push({
      id,
      depth: ancestorIds.length,
      childCount: childIds.length,
      ancestorIds,
      ...(storedParentId !== undefined &&
        !parentIds.has(storedParentId) && { detachedParentId: storedParentId }),
    });
    for (const childId of childIds.toReversed()) {
      pending.push({ id: childId, ancestorIds: [...ancestorIds, id] });
    }
  }
  return rows;
}
