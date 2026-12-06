import { $findMatchingParent } from '@lexical/utils';
import {
  $createRangeSelection,
  $getNodeByKey,
  $getSelection,
  $isElementNode,
  $isRangeSelection,
  $isRootOrShadowRoot,
  $setSelection,
  type ElementNode,
  type LexicalEditor,
  type NodeKey,
} from 'lexical';

/**
 * Where a command that embeds something the person still has to choose
 * (a database, a query) was run. The pending embed is local UI: nothing is
 * written to the document until a choice is confirmed, so collaborators,
 * version history and the drive never see it.
 */
export type PendingEmbedAnchor = {
  /** The block the command ran in; the placeholder replaces or follows it. */
  blockKey: NodeKey;
  /** The caret when the command ran, to insert at or return to. */
  point: { key: NodeKey; offset: number; type: 'text' | 'element' };
  /** The caret's surroundings then: an edit since, by anyone, moves the offset. */
  shape: string;
};

/** DOM-only marker on the anchor block; Lexical never reads or saves it. */
export const PENDING_EMBED_ATTRIBUTE = 'data-pending-embed';

/** An empty block shows the placeholder in its place, others below them. */
export type PendingEmbedPlacement = 'replace' | 'after';

function $blockOf(key: NodeKey): ElementNode | null {
  const node = $getNodeByKey(key);
  if (!node) return null;
  const block = $findMatchingParent(
    node,
    (candidate) =>
      $isElementNode(candidate) &&
      !candidate.isInline() &&
      !$isRootOrShadowRoot(candidate)
  );
  return $isElementNode(block) ? block : null;
}

/**
 * What the point's offset counts: a text node's characters, or an element's
 * children (each by key and text, since a reformat keeps keys but moves text).
 */
function $pointShape(point: PendingEmbedAnchor['point']): string | undefined {
  const node = $getNodeByKey(point.key);
  if (!node?.isAttached()) return;
  if (point.type === 'text' || !$isElementNode(node))
    return node.getTextContent();
  return JSON.stringify(
    node.getChildren().map((child) => [child.getKey(), child.getTextContent()])
  );
}

/** The caret's block and position, when the caret is a collapsed range. */
export function $capturePendingEmbedAnchor(): PendingEmbedAnchor | null {
  const selection = $getSelection();
  if (!$isRangeSelection(selection)) return null;
  const { key, offset, type } = selection.anchor;
  const block = $blockOf(key);
  if (!block) return null;
  const point = { key, offset, type };
  return { blockKey: block.getKey(), point, shape: $pointShape(point) ?? '' };
}

/** Where the placeholder goes, or undefined once its block is gone. */
export function $pendingEmbedPlacement(
  anchor: PendingEmbedAnchor
): PendingEmbedPlacement | undefined {
  const block = $getNodeByKey(anchor.blockKey);
  if (!$isElementNode(block) || !block.isAttached()) return;
  return block.isEmpty() ? 'replace' : 'after';
}

/**
 * Puts the caret back where the command ran, or at the end of its block when
 * what the offset counts has since changed or moved to another block, here or
 * by a collaborator. False when the block is gone.
 */
export function $restorePendingEmbedSelection(
  anchor: PendingEmbedAnchor
): boolean {
  const block = $getNodeByKey(anchor.blockKey);
  if (!$isElementNode(block) || !block.isAttached()) return false;
  const { key, offset, type } = anchor.point;
  // A split can carry the caret's node, unchanged, into a new block.
  const unchanged =
    $pointShape(anchor.point) === anchor.shape &&
    $blockOf(key)?.getKey() === anchor.blockKey;
  if (unchanged) {
    const selection = $createRangeSelection();
    selection.anchor.set(key, offset, type);
    selection.focus.set(key, offset, type);
    $setSelection(selection);
    return true;
  }
  block.selectEnd();
  return true;
}

/** Whether the pending embed's block still exists in `editor`. */
export function pendingEmbedPlacement(
  editor: LexicalEditor,
  anchor: PendingEmbedAnchor
): PendingEmbedPlacement | undefined {
  return editor.getEditorState().read(() => $pendingEmbedPlacement(anchor));
}
