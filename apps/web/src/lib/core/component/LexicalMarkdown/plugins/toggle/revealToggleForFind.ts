import {
  $closedDetailsAncestors,
  $revealInDetails,
  BACKGROUND_UPDATE_TAGS,
} from '@macro-inc/lexical-core';
import { $getNodeByKey, type LexicalEditor, type NodeKey } from 'lexical';

/** Reveal the match before its element is measured for scrolling. */
export function revealToggleForFind(
  editor: LexicalEditor,
  matchKey: NodeKey,
  canEdit: boolean
): (() => void) | undefined {
  if (canEdit && editor.isEditable()) {
    editor.update(
      () => {
        const node = $getNodeByKey(matchKey);
        if (node) $revealInDetails(node);
      },
      { discrete: true, tag: BACKGROUND_UPDATE_TAGS }
    );
    return;
  }

  const ancestors = editor.getEditorState().read(() => {
    const node = $getNodeByKey(matchKey);
    return node
      ? $closedDetailsAncestors(node).map((details) => details.getKey())
      : [];
  });
  const revealed: HTMLElement[] = [];
  for (const key of ancestors) {
    const element = editor.getElementByKey(key);
    if (!element) continue;
    element.dataset.findRevealed = '';
    revealed.push(element);
  }
  return () => {
    for (const element of revealed) delete element.dataset.findRevealed;
  };
}
