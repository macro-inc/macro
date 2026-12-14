/**
 * `list` with the item at `from` moved to `to` (both clamped to the list).
 * Returns `list` itself when nothing moves, so callers can skip the update.
 */
export function moveItem<T>(
  list: readonly T[],
  from: number,
  to: number
): readonly T[] {
  if (from < 0 || from >= list.length) return list;
  const target = Math.max(0, Math.min(to, list.length - 1));
  if (target === from) return list;
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(target, 0, item as T);
  return next;
}
