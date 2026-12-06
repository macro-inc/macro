import type { NodeKey } from 'lexical';

export type ImageCommentActionsProps = {
  /** The image node the actions apply to. */
  nodeKey: NodeKey;
  /** Whether the person can edit the document (not only comment). */
  canEdit: boolean;
};

/**
 * The image toolbar's leading slot for Comment and React. It renders its own
 * `Toolbar.Group` and the `Toolbar.Divider` after it, or nothing.
 */
export function ImageCommentActions(_props: ImageCommentActionsProps) {
  return null;
}
