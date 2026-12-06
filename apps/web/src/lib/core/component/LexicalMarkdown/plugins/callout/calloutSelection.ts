/**
 * @file Turn into Callout and back, for the blocks a selection touches.
 */
import { $findMatchingParent } from '@lexical/utils';
import {
  $isCalloutNode,
  $liftOutOfCallouts,
  $wrapInCallout,
  type CalloutTone,
} from '@macro-inc/lexical-core';
import {
  $isRootOrShadowRoot,
  type LexicalNode,
  type NodeKey,
  type RangeSelection,
} from 'lexical';

function $uniqueInOrder(nodes: (LexicalNode | null)[]): LexicalNode[] {
  const seen = new Set<NodeKey>();
  const result: LexicalNode[] = [];
  for (const node of nodes) {
    if (!node || seen.has(node.getKey())) continue;
    seen.add(node.getKey());
    result.push(node);
  }
  return result;
}

/**
 * The nodes a selection touches. getNodes() leaves out an empty block's
 * element anchor, so it is added back; like $setBlocksType, a range ending at
 * a block's start leaves that block out.
 */
function $selectionNodes(selection: RangeSelection): LexicalNode[] {
  const [start, end] = selection.isBackward()
    ? [selection.focus, selection.anchor]
    : [selection.anchor, selection.focus];
  const nodes = [start.getNode(), ...selection.getNodes()];
  if (selection.isCollapsed() || end.offset !== 0) return nodes;
  const endBlock = $blockOf(end.getNode());
  if (!endBlock || endBlock.is($blockOf(start.getNode()))) return nodes;
  return nodes.filter((node) => !$blockOf(node)?.is(endBlock));
}

/** A node's block: on the page, or directly inside a callout. */
function $blockOf(node: LexicalNode): LexicalNode | null {
  return $findMatchingParent(node, (candidate) => {
    const parent = candidate.getParent();
    return $isRootOrShadowRoot(parent) || $isCalloutNode(parent);
  });
}

/** The top-level blocks a selection touches, in document order. */
export function $selectedTopBlocks(selection: RangeSelection): LexicalNode[] {
  return $uniqueInOrder(
    $selectionNodes(selection).map((node) =>
      $isRootOrShadowRoot(node) ? null : node.getTopLevelElement()
    )
  );
}

/** The blocks a selection touches directly inside callouts. */
function $selectedCalloutBlocks(selection: RangeSelection): LexicalNode[] {
  return $uniqueInOrder(
    $selectionNodes(selection).map((node) =>
      $findMatchingParent(node, (candidate) =>
        $isCalloutNode(candidate.getParent())
      )
    )
  );
}

/** Turn into Callout: wraps the selected top-level blocks in one callout. */
export function $turnSelectionIntoCallout(
  selection: RangeSelection,
  tone?: CalloutTone
): boolean {
  return $wrapInCallout($selectedTopBlocks(selection), tone) !== null;
}

/** Turn into Normal text: moves the selected blocks out of their callouts. */
export function $liftSelectionOutOfCallouts(selection: RangeSelection): void {
  $liftOutOfCallouts($selectedCalloutBlocks(selection));
}
