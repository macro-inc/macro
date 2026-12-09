/**
 * The ids of the nodes above `id` in a tree, nearest first. The chain ends at
 * a node that `parentOf` gives no parent for. In a parent loop it ends before
 * it comes back to `id` or lists an id twice.
 */
export function ancestorIds(
  id: string,
  parentOf: (id: string) => string | undefined
): string[] {
  const chain: string[] = [];
  const seen = new Set([id]);
  let current = parentOf(id);
  while (current !== undefined && !seen.has(current)) {
    chain.push(current);
    seen.add(current);
    current = parentOf(current);
  }
  return chain;
}
