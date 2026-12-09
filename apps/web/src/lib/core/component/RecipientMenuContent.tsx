import { Combobox, useComboboxContext } from '@kobalte/core/combobox';
import type { ComponentProps } from 'solid-js';
import { createTopRowHighlight } from './recipient-highlight';

/** Kobalte's default dismissal schedules a second close. It can arrive after
 * the user refocuses and types a new query, cancelling the new window. While
 * open, the menu keeps the highlight on its first row as the rows change. */
export function RecipientMenuContent(
  props: ComponentProps<typeof Combobox.Content>
) {
  const context = useComboboxContext();
  createTopRowHighlight(context.listState);
  return (
    <Combobox.Content
      {...props}
      onInteractOutside={(event) => {
        props.onInteractOutside?.(event);
        if (event.defaultPrevented) return;
        event.preventDefault();
        context.resetInputValue(
          context.listState().selectionManager().selectedKeys()
        );
        context.close();
      }}
    />
  );
}
