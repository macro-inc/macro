import { t } from '@app/lib/i18n';
import { $isHeadingNode } from '@lexical/rich-text';
import { mergeRegister } from '@lexical/utils';
import {
  $getSelection,
  $isElementNode,
  $isParagraphNode,
  $isRangeSelection,
  $isRootNode,
  BLUR_COMMAND,
  COMMAND_PRIORITY_LOW,
  type EditorState,
  FOCUS_COMMAND,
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
    let focused = false;
    let hinted: HTMLElement | null = null;

    const clear = () => {
      hinted?.removeAttribute(EMPTY_LINE_HINT_ATTRIBUTE);
      hinted = null;
    };

    const refresh = (state: EditorState = editor.getEditorState()) => {
      const target =
        focused && editor.isEditable() && !editorIsEmpty(state)
          ? state.read($hintTarget)
          : undefined;
      const element = target ? editor.getElementByKey(target.key) : null;
      if (element !== hinted) clear();
      if (!target || !element) return;
      element.setAttribute(EMPTY_LINE_HINT_ATTRIBUTE, target.hint);
      hinted = element;
    };

    const setFocused = (next: boolean) => {
      focused = next;
      refresh();
      return false;
    };

    focused =
      editor.getRootElement()?.contains(document.activeElement) ?? false;
    refresh();

    return mergeRegister(
      editor.registerUpdateListener(({ editorState }) => refresh(editorState)),
      editor.registerEditableListener(() => refresh()),
      editor.registerCommand(
        FOCUS_COMMAND,
        () => setFocused(true),
        COMMAND_PRIORITY_LOW
      ),
      editor.registerCommand(
        BLUR_COMMAND,
        () => setFocused(false),
        COMMAND_PRIORITY_LOW
      ),
      clear
    );
  };
}
