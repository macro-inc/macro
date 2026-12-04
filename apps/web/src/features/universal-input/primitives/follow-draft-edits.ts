import type { DraftEdit } from '../context/input-session';
import type { UniversalInputController } from './universal-input';

/** Applies the draft editor's changes to the draft, then tells the host. */
export function followDraftEdits(
  controller: Pick<
    UniversalInputController,
    'draft' | 'sending' | 'setText' | 'reformat'
  >,
  options: {
    /** The draft was given back with its text selected. */
    restored: boolean;
    onTextChange?: (text: string, edit: { composing: boolean }) => void;
  }
) {
  // A restored draft starts over when its first edit replaces all of its
  // text; any other edit keeps its type and fields.
  let restored = options.restored;
  return (text: string, edit: DraftEdit) => {
    if (controller.sending()) return;
    if (restored) {
      if (edit.replacedAll) controller.setText('');
      restored = false;
    }
    // A composition's end is reported even when it left the text as it was,
    // and setting the same text would start inference over. Formatting alone
    // leaves the words, so the controller decides what it changes.
    if (text !== controller.draft().text) {
      if (edit.sameWords) controller.reformat(text);
      else controller.setText(text);
    }
    options.onTextChange?.(text, { composing: edit.composing });
  };
}
