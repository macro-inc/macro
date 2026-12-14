import { useComboboxContext } from '@kobalte/core/combobox';
import { createEffect, on } from 'solid-js';

/**
 * Typing highlights the first row, so Enter picks it and the arrows move from
 * there, as in the timezone picker and the command menu. Kobalte clears the
 * highlight after each input change, so set it after that. When the rows
 * reload under the same search, a row the person moved the highlight to stays
 * highlighted while it is listed.
 */
export function HighlightFirstMatch(props: { rows: () => readonly unknown[] }) {
  const combobox = useComboboxContext();
  let search: string | undefined;
  let top: string | undefined;
  createEffect(
    on([props.rows, () => combobox.inputValue()], () =>
      queueMicrotask(() => {
        const typed = combobox.inputValue()?.trim();
        if (!combobox.isOpen() || !typed) return;
        const list = combobox.listState();
        const collection = list.collection();
        const manager = list.selectionManager();
        const focused = manager.focusedKey();
        const moved =
          typed === search &&
          focused !== undefined &&
          focused !== top &&
          collection.getItem(focused) !== undefined;
        search = typed;
        top = collection.getFirstKey();
        if (!moved) manager.setFocusedKey(top);
      })
    )
  );
  return null;
}

/**
 * For a combobox input's native `on:keydown`, which runs before Kobalte's
 * delegated handler: the Enter that confirms an input method's text must not
 * pick the highlighted row.
 */
export function leaveComposingEnter(event: KeyboardEvent) {
  if (event.key === 'Enter' && (event.isComposing || event.keyCode === 229))
    event.stopPropagation();
}
