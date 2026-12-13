import { $findMatchingParent } from '@lexical/utils';
import {
  $closedDetailsAncestors,
  $isDetailsNode,
  $isDetailsSummaryNode,
} from '@macro-inc/lexical-core';
import {
  $isElementNode,
  $isRootNode,
  type ElementNode,
  type LexicalNode,
  type RangeSelection,
} from 'lexical';

export function $isPageBlock(node: LexicalNode): boolean {
  return $isRootNode(node.getParent());
}

export function $selectionIsAtPageLevel(selection: RangeSelection): boolean {
  return [selection.anchor, selection.focus].every((point) => {
    const node = point.getNode();
    if ($isRootNode(node)) return true;
    const block = $findMatchingParent(
      node,
      (candidate) => !candidate.isInline()
    );
    return block !== null && $isPageBlock(block);
  });
}

export function $deletionCrossesClosedToggle(
  selection: RangeSelection,
  backward: boolean
): boolean {
  if (!selection.isCollapsed()) return false;
  const { anchor } = selection;
  let node: LexicalNode | null = anchor.getNode();
  const end = $isElementNode(node)
    ? node.getChildrenSize()
    : node.getTextContentSize();
  if (anchor.offset !== (backward ? 0 : end)) return false;

  while (node) {
    const parent: ElementNode | null = node.getParent();
    const neighbor: LexicalNode | null = backward
      ? node.getPreviousSibling()
      : node.getNextSibling();
    if (neighbor) {
      return (
        ($isDetailsNode(neighbor) && !neighbor.isOpen()) ||
        (!backward &&
          $isDetailsSummaryNode(node) &&
          $isDetailsNode(parent) &&
          !parent.isOpen())
      );
    }
    node = parent;
  }
  return false;
}

export function $moveHiddenSelectionToTitles(
  selection: RangeSelection
): boolean {
  let moved = false;
  for (const point of [selection.anchor, selection.focus]) {
    const summary = $closedDetailsAncestors(point.getNode())
      .at(-1)
      ?.getFirstChild();
    if (!$isDetailsSummaryNode(summary)) continue;
    point.set(summary.getKey(), summary.getChildrenSize(), 'element');
    moved = true;
  }
  return moved;
}
