import { $isCodeNode } from '@lexical/code';
import { $isListItemNode, $isListNode, type ListItemNode } from '@lexical/list';
import { $isHeadingNode, $isQuoteNode } from '@lexical/rich-text';
import {
  $invalidateId,
  $isCommentNode,
  $wrapInCallout,
  idState,
  localState,
  peerIdState,
  sharedPeersState,
} from '@macro-inc/lexical-core';
import {
  $copyNode,
  $createParagraphNode,
  $createRangeSelection,
  $createRangeSelectionFromDom,
  $getNodeByKey,
  $getRoot,
  $getSelection,
  $isElementNode,
  $isParagraphNode,
  $isRangeSelection,
  $isRootNode,
  $parseSerializedNode,
  getDOMSelection,
  isSelectionWithinEditor,
  type LexicalEditor,
  type LexicalNode,
  NODE_STATE_KEY,
  type NodeKey,
  type PointType,
  type SerializedLexicalNode,
} from 'lexical';
import { match } from 'ts-pattern';
import {
  type BlockTransformType,
  NODE_TRANSFORM,
  type NodeTransformType,
} from '../node-transform/nodeTransformPlugin';
import { $wrapInToggle } from '../toggle/toggleSelection';

export function $isListNestingWrapper(node: LexicalNode): node is ListItemNode {
  return (
    $isListItemNode(node) &&
    node.getChildrenSize() > 0 &&
    node.getChildren().every($isListNode)
  );
}

export function $collectNestedGroup(item: ListItemNode): ListItemNode[] {
  const group = [item];
  const indent = item.getIndent();
  let sibling = item.getNextSibling();

  while (
    $isListItemNode(sibling) &&
    (sibling.getIndent() > indent || $isListNestingWrapper(sibling))
  ) {
    group.push(sibling);
    sibling = sibling.getNextSibling();
  }
  return group;
}

function $getMenuBlock(node: LexicalNode): LexicalNode | null {
  let child = node;
  let parent = child.getParent();
  while (parent && !$isRootNode(parent)) {
    if ($isListItemNode(child) && $isRootNode(parent.getParent())) {
      // The top-level item owns its indented children, as it does for drag.
      while ($isListNestingWrapper(child)) {
        const previous = child.getPreviousSibling();
        if (!previous) return null;
        child = previous;
      }
      return child;
    }
    child = parent;
    parent = parent.getParent();
  }
  if (!parent || $isListNode(child)) return null;
  return child;
}

function $getPointBlock(point: PointType) {
  const node = point.getNode();
  if (!$isRootNode(node) && !$isListNode(node)) return $getMenuBlock(node);

  const childAtOffset = node.getChildAtIndex(point.offset);
  let child = childAtOffset ?? node.getLastChild();
  if ($isListNode(child)) {
    child = childAtOffset ? child.getFirstChild() : child.getLastChild();
  }
  return child ? $getMenuBlock(child) : null;
}

function $isAtBlockStart(point: PointType, block: LexicalNode) {
  const node = point.getNode();
  if ($isRootNode(node) || $isListNode(node)) {
    return (
      point.offset < node.getChildrenSize() && $getPointBlock(point) === block
    );
  }
  if (point.offset !== 0) return false;
  let child = node;
  while (child !== block) {
    if (child.getPreviousSibling()) return false;
    const parent = child.getParent();
    if (!parent) return false;
    child = parent;
  }
  return true;
}

/** Resolve the menu targets before focus leaves the editable root. */
export function $getBlockMenuKeys(
  editor: LexicalEditor,
  clicked?: LexicalNode
): NodeKey[] {
  let selection = $getSelection();
  const root = editor.getRootElement();
  const domSelection = root && getDOMSelection(root.ownerDocument.defaultView);
  // The shortcut can arrive before Lexical processes the latest selectionchange.
  if (
    domSelection &&
    (!selection || $isRangeSelection(selection)) &&
    isSelectionWithinEditor(
      editor,
      domSelection.anchorNode,
      domSelection.focusNode
    )
  ) {
    selection = $createRangeSelectionFromDom(domSelection, editor) ?? selection;
  }
  const blocks = new Set<NodeKey>();
  if (selection) {
    const add = (block: LexicalNode | null) => {
      if (block) blocks.add(block.getKey());
    };

    if ($isRangeSelection(selection)) {
      const [start, end] = selection.isBackward()
        ? [selection.focus, selection.anchor]
        : [selection.anchor, selection.focus];
      const startBlock = $getPointBlock(start);
      const endBlock = $getPointBlock(end);
      const excludeEnd =
        endBlock && endBlock !== startBlock && $isAtBlockStart(end, endBlock);

      add(startBlock);
      if (!selection.isCollapsed()) {
        for (const node of selection.getNodes()) {
          const block = $getMenuBlock(node);
          if (excludeEnd && block === endBlock) continue;
          add(block);
        }
        if (!excludeEnd) add(endBlock);
      }
    } else {
      for (const node of selection.getNodes()) add($getMenuBlock(node));
    }
  }

  if (clicked && !blocks.has(clicked.getKey())) return [clicked.getKey()];
  return [...blocks];
}

/** Check that the original menu range still covers exactly these blocks. */
export function $getMenuBlocks(keys: readonly NodeKey[]) {
  const blocks: LexicalNode[] = [];
  let previous: LexicalNode | undefined;
  for (const key of keys) {
    const node = $getNodeByKey(key);
    if (!node?.isAttached() || $getMenuBlock(node) !== node) return [];
    if (previous && $getNextMenuBlock(previous) !== node) return [];
    blocks.push(node);
    previous = node;
  }
  return blocks;
}

function $getNextMenuBlock(block: LexicalNode): LexicalNode | null {
  let next = block.getNextSibling();
  if ($isListItemNode(block)) {
    while (next && $isListNestingWrapper(next)) next = next.getNextSibling();
    if (next) return next;
    next = block.getParent()?.getNextSibling() ?? null;
  }
  return $isListNode(next) ? next.getFirstChild() : next;
}

export function $isTextMenuBlock(node: LexicalNode) {
  return (
    ($isParagraphNode(node) ||
      $isHeadingNode(node) ||
      $isQuoteNode(node) ||
      $isCodeNode(node) ||
      $isListItemNode(node)) &&
    node.getChildren().every((child) => child.isInline())
  );
}

/** The Turn into entry a block already is, so the menu can check it. */
export function $getMenuBlockTransform(
  block: LexicalNode
): NodeTransformType | null {
  if ($isParagraphNode(block)) return 'paragraph';
  if ($isQuoteNode(block)) return 'quote';
  if ($isCodeNode(block)) return 'code';
  if ($isHeadingNode(block)) {
    return match(block.getTag())
      .returnType<NodeTransformType | null>()
      .with('h1', () => 'heading1')
      .with('h2', () => 'heading2')
      .with('h3', () => 'heading3')
      .otherwise(() => null);
  }
  if ($isListItemNode(block)) {
    const list = block.getParent();
    return $isListNode(list) ? `list-${list.getListType()}` : null;
  }
  return null;
}

export function $getWholeBlockTextRange(blocks: LexicalNode[]) {
  const text = blocks.flatMap((block) =>
    $isElementNode(block) ? block.getAllTextNodes() : []
  );
  const first = text[0];
  const last = text.at(-1);
  if (!first || !last) return null;
  const range = $createRangeSelection();
  range.setTextNodeRange(first, 0, last, last.getTextContentSize());
  return range.isCollapsed() ? null : range;
}

type SerializedBlock = SerializedLexicalNode & {
  children?: SerializedBlock[];
};

// States that name one particular node, so a copy must not carry them.
const IDENTITY_STATE_KEYS: string[] = [
  idState.key,
  peerIdState.key,
  sharedPeersState.key,
  localState.key,
];

function $serializeBlockTree(node: LexicalNode): SerializedBlock[] {
  // A duplicated block carries its contents, but a comment anchor belongs to
  // the original thread.
  const children = $isElementNode(node)
    ? node.getChildren().flatMap($serializeBlockTree)
    : [];
  if ($isCommentNode(node)) return children;

  const json: SerializedBlock = node.exportJSON();
  const state = json[NODE_STATE_KEY];
  if (state) {
    const kept = Object.fromEntries(
      Object.entries(state).filter(
        ([key]) => !IDENTITY_STATE_KEYS.includes(key)
      )
    );
    if (Object.keys(kept).length) json[NODE_STATE_KEY] = kept;
    else delete json[NODE_STATE_KEY];
  }
  if ($isElementNode(node)) json.children = children;
  return [json];
}

/**
 * Copy a block the way paste does, through its JSON. A cloned node keeps
 * instance caches, such as a decorator component bound to the original's key,
 * so editing the copy would edit the original.
 */
function $copyBlockTree(node: LexicalNode): LexicalNode[] {
  return $serializeBlockTree(node).map((json) => $parseSerializedNode(json));
}

export function $duplicateMenuBlocks(blocks: LexicalNode[]) {
  for (const block of blocks) {
    const group = $isListItemNode(block) ? $collectNestedGroup(block) : [block];
    let anchor = group[group.length - 1];
    for (const copy of group.flatMap($copyBlockTree)) {
      anchor.insertAfter(copy, false);
      anchor = copy;
    }
  }
}

export function $deleteMenuBlocks(blocks: LexicalNode[]) {
  for (const block of blocks) {
    const group = $isListItemNode(block) ? $collectNestedGroup(block) : [block];
    const parent = block.getParent();
    for (const member of group) member.remove();
    if ($isListNode(parent) && parent.isEmpty()) parent.remove();
  }

  const root = $getRoot();
  if (root.isEmpty()) {
    const paragraph = $createParagraphNode();
    root.append(paragraph);
    paragraph.select();
  }
}

function isListMenuTransform(transform: BlockTransformType) {
  return (
    transform === 'list-bullet' ||
    transform === 'list-number' ||
    transform === 'list-check'
  );
}

/** Callout and toggle wrap the blocks instead of retyping each one. */
function isWrapMenuTransform(
  transform: BlockTransformType
): transform is 'callout' | 'toggle' {
  return transform === 'callout' || transform === 'toggle';
}

export function $canTransformMenuBlock(
  block: LexicalNode,
  transform: BlockTransformType
) {
  if (!$isTextMenuBlock(block)) return false;
  if (isWrapMenuTransform(transform)) {
    // Only whole page blocks: a list item would take its list along, and a
    // code block can neither title a toggle nor sit in a callout.
    return $isRootNode(block.getParent()) && !$isCodeNode(block);
  }
  if (!$isListItemNode(block)) return true;
  // A non-list block has nowhere to put an item's indented children.
  return (
    isListMenuTransform(transform) || $collectNestedGroup(block).length === 1
  );
}

function $isolateListItem(item: ListItemNode) {
  const list = item.getParent();
  if (!$isListNode(list)) return;
  const group = $collectNestedGroup(item);
  if (group.length === list.getChildrenSize()) return;

  // Lexical's list commands act on the whole list. Split around the selected
  // item first so the command leaves its unselected siblings alone.
  const before = item.getPreviousSiblings();
  const after = group[group.length - 1].getNextSiblings();
  const isolated = $copyNode(list);
  $invalidateId(isolated);
  if (after.length) {
    const trailing = $copyNode(list);
    $invalidateId(trailing);
    if (list.getListType() === 'number' && $isListItemNode(after[0])) {
      trailing.setStart(after[0].getValue());
    }
    list.insertAfter(trailing, false);
    trailing.append(...after);
  }
  list.insertAfter(isolated, false);
  isolated.append(...group);
  if (!before.length) list.remove();
}

export function $transformMenuBlocks(
  editor: LexicalEditor,
  blocks: LexicalNode[],
  transform: BlockTransformType
) {
  if (!blocks.every((block) => $canTransformMenuBlock(block, transform)))
    return;

  // Several blocks go into one callout or toggle, as from a text selection.
  if (transform === 'toggle') {
    $wrapInToggle(blocks);
    return;
  }
  if (transform === 'callout') {
    const last = $wrapInCallout(blocks)?.getLastChild();
    if ($isElementNode(last)) last.selectEnd();
    return;
  }

  for (const block of blocks) {
    if ($isListItemNode(block) && isListMenuTransform(transform)) {
      const list = block.getParent();
      if ($isListNode(list) && `list-${list.getListType()}` === transform)
        continue;
      $isolateListItem(block);
    }
    block.selectStart();
    editor.dispatchCommand(NODE_TRANSFORM, transform);
  }
}
