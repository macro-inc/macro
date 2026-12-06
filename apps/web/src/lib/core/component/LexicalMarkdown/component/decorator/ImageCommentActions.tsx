import { t } from '@app/lib/i18n';
import { useBlockSlot } from '@block-md/comments/blockSlot';
import {
  COMMENT_ON_BLOCK_COMMAND,
  OPEN_BLOCK_REACTION_PICKER_COMMAND,
} from '@core/component/LexicalMarkdown/plugins/comments/commentPlugin';
import { Toolbar } from '@ui/components/Toolbar';
import type { NodeKey } from 'lexical';
import { Show } from 'solid-js';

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
export function ImageCommentActions(props: ImageCommentActionsProps) {
  const slot = useBlockSlot(() => props.nodeKey);

  return (
    <Show when={slot?.canComment() && slot.blockId() ? slot : undefined}>
      {(slot) => (
        <>
          <Toolbar.Group>
            <Toolbar.Button
              data-image-comment
              onClick={() =>
                slot().editor.dispatchCommand(
                  COMMENT_ON_BLOCK_COMMAND,
                  props.nodeKey
                )
              }
            >
              {t('markdownImage.comment')}
            </Toolbar.Button>
            <Toolbar.Button
              data-image-react
              onClick={() =>
                slot().editor.dispatchCommand(
                  OPEN_BLOCK_REACTION_PICKER_COMMAND,
                  props.nodeKey
                )
              }
            >
              {t('markdownImage.react')}
            </Toolbar.Button>
          </Toolbar.Group>
          <Toolbar.Divider />
        </>
      )}
    </Show>
  );
}
