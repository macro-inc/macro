import { t } from '@app/lib/i18n';
import { $isHeadingNode } from '@lexical/rich-text';
import { mergeRegister } from '@lexical/utils';
import {
  $getSelection,
  $isElementNode,
  $isParagraphNode,
  $isRangeSelection,
  $isRootNode,
  type EditorState,
  type LexicalEditor,
  type NodeKey,
} from 'lexical';
import { editorIsEmpty } from '../../utils';
import type { PluginFunction } from '../pluginManager';

/** The attribute the stylesheet shows as the line's hint. */
export const EMPTY_LINE_HINT_ATTRIBUTE = 'data-empty-line-hint';

type HintTarget = { key: NodeKey; hint: string };

/**
 * The empty top-level paragraph or heading holding a collapsed caret, and what
 * its hint says: a paragraph offers the menus, a heading names its level.
 */
function $hintTarget(): HintTarget | undefined {
  const selection = $getSelection();
  if (!$isRangeSelection(selection) || !selection.isCollapsed()) return;
  const node = selection.anchor.getNode();
  if (!$isElementNode(node) || !node.isEmpty()) return;
  if (!$isRootNode(node.getParent())) return;
  if ($isParagraphNode(node)) {
    return { key: node.getKey(), hint: t('slashMenu.emptyLineHint') };
  }
  if ($isHeadingNode(node)) {
    const level = Number(node.getTag().slice(1));
    return {
      key: node.getKey(),
      hint: t('slashMenu.emptyHeadingHint', { level }),
    };
  }
}

/**
 * Shows a hint on the empty line holding the caret while the editor is
 * focused and editable. The hint is a DOM attribute, so it never enters the
 * document, its exports or other peers. A blank document keeps its own
 * placeholder instead.
 */
export function emptyLineHintPlugin(): PluginFunction {
  return (editor: LexicalEditor) => {
    let hinted: HTMLElement | null = null;

    const clear = () => {
      hinted?.removeAttribute(EMPTY_LINE_HINT_ATTRIBUTE);
      hinted = null;
    };

    // Focus is read from the DOM: Lexical skips its blur command while the
    // editor is read-only, so a remembered flag would go stale.
    const hasFocus = () =>
      editor.getRootElement()?.contains(document.activeElement) ?? false;

    const refresh = (
      state: EditorState = editor.getEditorState(),
      focused = hasFocus()
    ) => {
      const target =
        focused && editor.isEditable() ? state.read($hintTarget) : undefined;
      const show = target && !editorIsEmpty(state);
      const element = show ? editor.getElementByKey(target.key) : null;
      if (element !== hinted) clear();
      if (!target || !element) return;
      element.setAttribute(EMPTY_LINE_HINT_ATTRIBUTE, target.hint);
      hinted = element;
    };

    const onFocusIn = () => refresh();
    // While focus moves, the next element is only known from the event.
    const onFocusOut = (event: FocusEvent) => {
      const next = event.relatedTarget;
      const root = editor.getRootElement();
      refresh(undefined, next instanceof Node && !!root?.contains(next));
    };

    return mergeRegister(
      editor.registerRootListener((root, previous) => {
        previous?.removeEventListener('focusin', onFocusIn);
        previous?.removeEventListener('focusout', onFocusOut);
        root?.addEventListener('focusin', onFocusIn);
        root?.addEventListener('focusout', onFocusOut);
        refresh();
      }),
      editor.registerUpdateListener(({ editorState }) => refresh(editorState)),
      editor.registerEditableListener(() => refresh()),
      () => {
        const root = editor.getRootElement();
        root?.removeEventListener('focusin', onFocusIn);
        root?.removeEventListener('focusout', onFocusOut);
        clear();
      }
    );
  };
}
