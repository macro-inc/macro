import { $findMatchingParent } from '@lexical/utils';
import {
  $closedDetailsAncestors,
  $createDetailsNode,
  $createDetailsSummaryNode,
  $isDetailsNode,
  $isDetailsSummaryNode,
  type DetailsNode,
} from '@macro-inc/lexical-core';
import {
  $createTextNode,
  $isElementNode,
  $isRootNode,
  type ElementNode,
  type LexicalNode,
  type RangeSelection,
} from 'lexical';

export function $isPageBlock(node: LexicalNode): boolean {
  return $isRootNode(node.getParent());
}

/**
 * Wraps page-level blocks in one open toggle placed where the first was. The
 * first block's text becomes the title and the rest the body; a first block
 * with structure (a list, a table) keeps it in the body under a text title.
 * Puts the caret at the end of the title.
 */
export function $wrapInToggle(blocks: LexicalNode[]): DetailsNode | null {
  if (!blocks.every($isPageBlock)) return null;
  const [first, ...rest] = blocks;
  if (!first || ($isDetailsNode(first) && rest.length === 0)) return null;

  const details = $createDetailsNode(true);
  const summary = $createDetailsSummaryNode();
  first.insertBefore(details);
  details.append(summary);
  if (
    $isElementNode(first) &&
    first.getChildren().every((child) => child.isInline())
  ) {
    summary.append(...first.getChildren());
    first.remove();
  } else {
    // Keep structures such as lists, tables and media intact in the body.
    const title = first.getTextContent().replace(/\s*\n\s*/g, ' ');
    if (title) summary.append($createTextNode(title));
    details.append(first);
  }
  details.append(...rest);
  summary.selectEnd();
  return details;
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
