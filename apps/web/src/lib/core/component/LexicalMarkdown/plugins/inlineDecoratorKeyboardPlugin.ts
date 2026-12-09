import { mergeRegister } from '@lexical/utils';
import {
  $getNearestNodeFromDOMNode,
  $isDecoratorNode,
  BEFORE_INPUT_COMMAND,
  COMMAND_PRIORITY_LOW,
  isSelectionCapturedInDecoratorInput,
  type LexicalEditor,
} from 'lexical';
import { $removeNodeAndRestoreSelection } from './shared/removeNodeAndRestoreSelection';

/**
 * Some Android keyboards (AOSP-based ones such as HeliBoard) delete with
 * `deleteSurroundingText`, which the browser sends as a `beforeinput` whose
 * target range holds the characters to delete. Beside a chip that is the
 * chip's label, or the word break that parts it from the caret
 * (`DecoratorRenderer`'s `WordSeparator`). Lexical can't place a selection
 * inside a decorator, so it used to leave the deletion to the browser, which
 * can't edit the chip either: nothing was deleted and the caret was lost.
 * Delete the whole decorator instead, as Backspace beside it does.
 */
function $deleteInlineDecorator(event: InputEvent) {
  if (
    event.inputType !== 'deleteContentBackward' &&
    event.inputType !== 'deleteContentForward'
  ) {
    return false;
  }

  // Only a deletion within one chip: one that runs on past it (a selection
  // dragged from inside the chip) is left to Lexical.
  const range = event.getTargetRanges()[0];
  if (!range) return false;
  const node = $getNearestNodeFromDOMNode(range.startContainer);
  if (!$isDecoratorNode(node) || !node.isInline()) return false;
  if ($getNearestNodeFromDOMNode(range.endContainer) !== node) return false;

  event.preventDefault();
  $removeNodeAndRestoreSelection(node);
  return true;
}

/**
 * The browser can leave the caret inside a chip: when a keyboard empties the
 * word it was composing beside one, Gboard's space bar slides the caret
 * through its label, or a tap lands on its edge. Lexical has no selection
 * there and drops the caret, so typing and deleting did nothing. Move the
 * caret to the side of the chip it is on (before it when no text precedes it
 * in the chip, else after it) before Lexical reads it.
 */
function keepCaretOutsideInlineDecorators(
  editor: LexicalEditor,
  root: HTMLElement
) {
  const selection = root.ownerDocument.getSelection();
  const anchor = selection?.anchorNode;
  if (!selection?.isCollapsed || !anchor || !root.contains(anchor)) return;
  if (!editor.isEditable()) return;

  const element = anchor instanceof Element ? anchor : anchor.parentElement;
  const host = element?.closest<HTMLElement>('[data-lexical-decorator]');
  if (!host || !root.contains(host)) return;
  // Read the committed state: `editor.read` would commit pending updates
  // in the middle of the keyboard's input.
  const inline = editor.getEditorState().read(
    () => {
      const node = $getNearestNodeFromDOMNode(host);
      return (
        $isDecoratorNode(node) &&
        node.isInline() &&
        !isSelectionCapturedInDecoratorInput(anchor)
      );
    },
    { editor }
  );
  if (!inline) return;

  const textBefore = root.ownerDocument.createRange();
  textBefore.setStart(host, 0);
  textBefore.setEnd(anchor, selection.anchorOffset);
  const parent = host.parentNode;
  if (!parent) return;
  const index = Array.prototype.indexOf.call(parent.childNodes, host);
  const before = textBefore.toString().trim() === '';
  selection.collapse(parent, before ? index : index + 1);
}

/** Typing and deleting beside inline decorators with Android keyboards. */
export function inlineDecoratorKeyboardPlugin() {
  return (editor: LexicalEditor) => {
    let stopCaretListener = () => {};
    return mergeRegister(
      editor.registerCommand(
        BEFORE_INPUT_COMMAND,
        $deleteInlineDecorator,
        COMMAND_PRIORITY_LOW
      ),
      editor.registerRootListener((root) => {
        stopCaretListener();
        stopCaretListener = () => {};
        if (!root) return;

        // Lexical reads the caret in its own `selectionchange`, `keydown`,
        // `input` and `compositionend` handlers. Capturing listeners on the
        // same target run first.
        const ownerDocument = root.ownerDocument;
        const listener = () => keepCaretOutsideInlineDecorators(editor, root);
        ownerDocument.addEventListener('selectionchange', listener, true);
        root.addEventListener('keydown', listener, true);
        root.addEventListener('input', listener, true);
        root.addEventListener('compositionend', listener, true);
        stopCaretListener = () => {
          ownerDocument.removeEventListener('selectionchange', listener, true);
          root.removeEventListener('keydown', listener, true);
          root.removeEventListener('input', listener, true);
          root.removeEventListener('compositionend', listener, true);
        };
      })
    );
  };
}
