import { $getId } from '@macro-inc/lexical-core';
import {
  $getNearestNodeFromDOMNode,
  $isElementNode,
  type LexicalEditor,
  type LexicalNode,
} from 'lexical';
import { createStore } from 'solid-js/store';
import type { BlockHandleHover } from '../../component/misc/DraggableBlockMenu';

export type BlameTooltipState = {
  hovering: boolean;
  /**
   * The hovered block's stable id, then those of its descendants, joined by
   * spaces so a store write with the same block changes nothing.
   */
  nodeIds: string;
  /** The hovered drag handle, in viewport pixels. */
  handleLeft: number;
  handleTop: number;
  handleBottom: number;
};

export function createBlameTooltipStore() {
  return createStore<BlameTooltipState>({
    hovering: false,
    nodeIds: '',
    handleLeft: 0,
    handleTop: 0,
    handleBottom: 0,
  });
}

/**
 * A block with more nodes than this (a large table) is blamed by its first
 * ones: each id is one blame request.
 */
const MAX_BLAMED_NODES = 32;

/**
 * Stable Lexical ids to blame the block element (or its nearest ancestor that
 * has one) by. An edit records blame on the nodes it wrote: typing writes a
 * text node, and a change to the block itself (resizing a table column)
 * writes the block. So the block comes first, then leaves in document order,
 * then the elements between. Transient nodes with no id yet are skipped.
 */
function $resolveBlockIds(element: HTMLElement): string[] {
  let block: LexicalNode | null = $getNearestNodeFromDOMNode(element);
  while (block && !$getId(block)) block = block.getParent();
  if (!block) return [];
  const blockId = $getId(block)!;
  const leaves: string[] = [];
  const elements: string[] = [];
  const visit = (node: LexicalNode) => {
    if (leaves.length >= MAX_BLAMED_NODES - 1) return;
    const id = $getId(node);
    if (!$isElementNode(node)) {
      if (id && node !== block) leaves.push(id);
      return;
    }
    for (const child of node.getChildren()) visit(child);
    if (id && node !== block) elements.push(id);
  };
  visit(block);
  return [blockId, ...leaves, ...elements].slice(0, MAX_BLAMED_NODES);
}

/**
 * The blame label's state for a drag handle hover. The label belongs to the
 * handle, not the text: shown on a line hover it covered the lines around the
 * pointer.
 */
export function blameStateForHandle(
  editor: LexicalEditor,
  hover: BlockHandleHover | null
): Partial<BlameTooltipState> {
  if (!hover) return { hovering: false, nodeIds: '' };
  const ids = editor.read(() => $resolveBlockIds(hover.block));
  if (ids.length === 0) return { hovering: false, nodeIds: '' };
  return {
    hovering: true,
    nodeIds: ids.join(' '),
    handleLeft: hover.handle.left,
    handleTop: hover.handle.top,
    handleBottom: hover.handle.bottom,
  };
}
