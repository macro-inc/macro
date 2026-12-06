import { $getTableCellNodeFromLexicalNode } from '@lexical/table';
import {
  $createParagraphNode,
  $getRoot,
  $getSelection,
  $isParagraphNode,
  $isRangeSelection,
} from 'lexical';

export function $getDocumentInsertTarget() {
  const selection = $getSelection();
  if (selection === null) return 'body';
  if (!$isRangeSelection(selection) || !selection.isCollapsed()) {
    return 'blocked';
  }
  return $getTableCellNodeFromLexicalNode(selection.anchor.getNode())
    ? 'table-cell'
    : 'body';
}

/** Block-style commands operate on the whole paragraph under the caret. */
export function $selectDocumentInsertTarget(appendBlock: boolean) {
  if ($isRangeSelection($getSelection())) return;

  const root = $getRoot();
  const last = root.getLastChild();
  if ($isParagraphNode(last) && last.isEmpty()) {
    last.selectStart();
  } else if (appendBlock) {
    const paragraph = $createParagraphNode();
    root.append(paragraph);
    paragraph.selectStart();
  } else {
    root.select();
  }
}
