import type { NodeKey } from 'lexical';

export type ImageReactionsProps = {
  /** The image node the reactions are on. */
  nodeKey: NodeKey;
  /** Whether the person can edit the document (not only comment). */
  canEdit: boolean;
};

/**
 * Slot for the image's reaction chips. The image renders it in the flow right
 * under the picture, at its left edge; it owns its own top spacing and
 * renders nothing when there are no reactions.
 */
export function ImageReactions(_props: ImageReactionsProps) {
  return null;
}
