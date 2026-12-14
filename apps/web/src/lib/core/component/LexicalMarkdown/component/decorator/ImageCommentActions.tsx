import { t } from '@app/lib/i18n';
import { useBlockSlot } from '@block-md/comments/blockSlot';
import { COMMENT_ON_BLOCK_COMMAND } from '@core/component/LexicalMarkdown/plugins/comments/commentPlugin';
import ChatIcon from '@icon/system/regular/chat-teardrop.svg';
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
 * The image toolbar's leading slot for Comment. It renders its own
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
              size="icon-sm"
              aria-label={t('markdownImage.comment')}
              tooltip={t('markdownImage.comment')}
              onClick={() =>
                slot().editor.dispatchCommand(
                  COMMENT_ON_BLOCK_COMMAND,
                  props.nodeKey
                )
              }
            >
              <ChatIcon class="size-4 shrink-0 pointer-events-none" />
            </Toolbar.Button>
          </Toolbar.Group>
          <Toolbar.Divider />
        </>
      )}
    </Show>
  );
}
