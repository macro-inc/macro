import { raceTimeout, until } from '@solid-primitives/promise';
import { untrack } from 'solid-js';

/** How long an Undo waits for its row to be listed again. */
const RESTORED_ROW_WAIT_MS = 2_000;

type RestoredRow = {
  /** The row showing the restored item, while the list shows one. */
  listed: () => string | undefined;
  /** The row the list's cursor is on. */
  cursor: () => string | undefined;
  focus: (rowId: string) => void;
};

/**
 * Puts the list's cursor back on the row an Undo brings back. The list shows
 * that row again only once its queries hear of the Undo, after the Undo has
 * returned, so the cursor waits for the row; a cursor moved meanwhile stays
 * where it was put.
 */
export async function focusRestoredRow({ listed, cursor, focus }: RestoredRow) {
  const shown = untrack(listed);
  if (shown !== undefined) {
    focus(shown);
    return;
  }
  const cursorAtUndo = untrack(cursor);
  const restored = await raceTimeout(
    until(() => {
      if (cursor() !== cursorAtUndo) return { moved: true } as const;
      const rowId = listed();
      return rowId === undefined ? undefined : { rowId };
    }),
    RESTORED_ROW_WAIT_MS
  );
  if (restored === undefined || 'moved' in restored) return;
  focus(restored.rowId);
}
