import type { EntityActionListState } from './entity-action-context';

/**
 * Whether taking `entityIds` away moves the list on to another row. A list
 * that shows an entity open moves on only when they include it; any other
 * list moves on from its focused row.
 */
export function movesOnWithout(
  list: EntityActionListState,
  entityIds: ReadonlySet<string>
): boolean {
  if (!list.openEntity) return true;
  const open = list.openEntity.id();
  return open !== undefined && entityIds.has(open);
}

/**
 * Keeps the list on its open entity while `entityIds` go: focus that an
 * action moved onto one of their rows goes back to the open entity's row, and
 * a selection they aren't part of stays.
 */
export function stayOnOpenEntity(
  list: EntityActionListState,
  entityIds: ReadonlySet<string>
) {
  const focusedId = list.focus.id();
  const focused =
    focusedId === undefined ? undefined : list.items.get(focusedId);
  if (focused && entityIds.has(focused.original.id)) {
    list.openEntity?.refocus();
  }
  if ([...entityIds].some((id) => list.items.get(id)?.isSelected())) {
    list.selection.clear();
  }
}
