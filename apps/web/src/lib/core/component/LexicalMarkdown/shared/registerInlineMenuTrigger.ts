import { mergeRegister } from '@lexical/utils';
import {
  BEFORE_INPUT_COMMAND,
  COMMAND_PRIORITY_HIGH,
  type LexicalEditor,
} from 'lexical';

/**
 * Trigger before text insertion, including Android's Unidentified key events.
 * `onTrigger` returns whether it opened a search, which then holds the symbol.
 */
export function registerInlineMenuTrigger(
  editor: LexicalEditor,
  symbol: string,
  onTrigger: () => boolean
) {
  let handledKeyDown = false;
  let takenInput: InputEvent | null = null;
  const keyDown = (event: KeyboardEvent) => {
    handledKeyDown = event.key === symbol;
    if (handledKeyDown) onTrigger();
  };
  const reset = () => {
    handledKeyDown = false;
  };
  const beforeInput = (event: InputEvent) => {
    const alreadyHandled = handledKeyDown;
    reset();
    if (
      !alreadyHandled &&
      event.inputType === 'insertText' &&
      event.data === symbol &&
      !event.isComposing &&
      !event.defaultPrevented &&
      onTrigger()
    ) {
      takenInput = event;
    }
  };

  return mergeRegister(
    // A software keyboard sends no symbol keydown, so the search opens here,
    // after the browser fixed the event's target range at the old caret.
    // Lexical would insert the symbol at that range, outside the search,
    // and leave the caret there; the search already holds the symbol.
    editor.registerCommand(
      BEFORE_INPUT_COMMAND,
      (event) => {
        if (event !== takenInput) return false;
        takenInput = null;
        event.preventDefault();
        return true;
      },
      COMMAND_PRIORITY_HIGH
    ),
    editor.registerRootListener((root, previous) => {
      reset();
      if (previous) {
        previous.removeEventListener('keydown', keyDown);
        previous.removeEventListener('keyup', reset);
        previous.removeEventListener('beforeinput', beforeInput, true);
      }
      if (root) {
        root.addEventListener('keydown', keyDown);
        root.addEventListener('keyup', reset);
        // Validate the caret before Lexical inserts the trigger character.
        root.addEventListener('beforeinput', beforeInput, true);
      }
    })
  );
}
