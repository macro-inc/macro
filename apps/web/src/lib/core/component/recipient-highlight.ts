import type { useComboboxContext } from '@kobalte/core/combobox';
import { type Accessor, createEffect, untrack } from 'solid-js';

type ListState = ReturnType<ReturnType<typeof useComboboxContext>['listState']>;

/** After every change to the listed rows, highlights the first row that can
 * be picked, so Enter and Tab act on the row seen first. Kobalte drops the
 * highlight when its row leaves the list, and rows change under the same
 * text as the directory re-reads a page or scoped options arrive. A
 * highlight the person moved off the first row, with the arrow keys or the
 * pointer, stays on its row while that row is listed, and a page appended
 * below leaves a highlight where it is. Opening the list leaves the first
 * highlight to Kobalte and typing. */
export function createTopRowHighlight(listState: Accessor<ListState>) {
  let shown: readonly unknown[] | undefined;
  let top: string | undefined;
  createEffect(() => {
    const state = listState();
    const collection = state.collection();
    const manager = state.selectionManager();
    const keys = [...collection.getKeys()];
    const previous = shown;
    const previousTop = top;
    let first = collection.getFirstKey();
    // Disabled rows, such as recipients already added, can't be picked.
    while (first !== undefined && manager.isDisabled(first)) {
      first = collection.getKeyAfter(first);
    }
    shown = keys;
    top = first;
    if (!previous) return;
    const kept = previous.every((key, index) => keys[index] === key);
    if (kept && previous.length === keys.length) return;
    const appended = kept && previous.length > 0;
    const focused = untrack(() => manager.focusedKey());
    const listed =
      focused !== undefined && collection.getItem(focused) !== undefined;
    if (listed && (appended || focused !== previousTop)) return;
    manager.setFocusedKey(first);
  });
}
