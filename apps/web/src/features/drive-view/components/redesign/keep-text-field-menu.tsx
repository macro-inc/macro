import { isEditableInput } from '@core/util/isEditableInput';
import type { ParentProps } from 'solid-js';

/**
 * Lets a text field inside a right-click menu's trigger (an inline name
 * field) keep the browser's own menu, for copy and paste.
 */
export function KeepTextFieldMenu(props: ParentProps) {
  return (
    <div
      class="contents"
      onContextMenu={(event) => {
        if (isEditableInput(event.target as Element)) event.stopPropagation();
      }}
    >
      {props.children}
    </div>
  );
}
