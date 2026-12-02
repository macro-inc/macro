import { raceTimeout, until } from '@solid-primitives/promise';
import { untrack } from 'solid-js';
import type { EntityActionListState } from './entity-action-context';

/** How long an Undo waits for its row to be listed again. */
const RESTORED_ROW_WAIT_MS = 2_000;

/**
 * Puts the list's cursor back on the row an Undo brings back. The list shows
 * that row again only once its queries hear of the Undo, after the Undo has
 * returned, so the cursor waits for the row; a cursor moved meanwhile stays
 * where it was put.
 */
export async function focusRestoredRow(
  list: Pick<EntityActionListState, 'focus' | 'items'>,
  rowId: string
) {
  if (untrack(() => list.items.get(rowId))) {
    list.focus.set(rowId);
    return;
  }
  const cursorAtUndo = untrack(list.focus.id);
  const listed = await raceTimeout(
    until(() => list.items.get(rowId)),
    RESTORED_ROW_WAIT_MS
  );
  if (!listed || untrack(list.focus.id) !== cursorAtUndo) return;
  list.focus.set(rowId);
}
