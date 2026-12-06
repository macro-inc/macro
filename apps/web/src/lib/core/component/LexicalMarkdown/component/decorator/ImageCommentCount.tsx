import type { NodeKey } from 'lexical';

export type ImageCommentCountProps = {
  /** The image node the comments are on. */
  nodeKey: NodeKey;
  /** Whether the person can edit the document (not only comment). */
  canEdit: boolean;
};

/**
 * Slot for the image's comment count pill. The image places it in its top
 * right corner (absolutely positioned, over the picture); it renders the
 * pill, or nothing.
 */
export function ImageCommentCount(_props: ImageCommentCountProps) {
  return null;
}
