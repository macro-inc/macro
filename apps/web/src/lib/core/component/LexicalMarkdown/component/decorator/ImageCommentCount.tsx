import { t } from '@app/lib/i18n';
import { openBlockThreads } from '@block-md/comments/blockComments';
import { type BlockSlot, useBlockSlot } from '@block-md/comments/blockSlot';
import type { ThreadPayload } from '@block-md/comments/commentType';
import ChatIcon from '@icon/system/regular/chat-teardrop.svg';
import { Button } from '@ui';
import type { NodeKey } from 'lexical';
import { createMemo, Show } from 'solid-js';

export type ImageCommentCountProps = {
  /** The image node the comments are on. */
  nodeKey: NodeKey;
  /** Whether the person can edit the document (not only comment). */
  canEdit: boolean;
};

const NO_THREADS: ThreadPayload[] = [];

/**
 * Slot for the image's comment count pill. The image places it in its top
 * right corner (absolutely positioned, over the picture); it renders the
 * pill, or nothing.
 */
export function ImageCommentCount(props: ImageCommentCountProps) {
  const slot = useBlockSlot(() => props.nodeKey);
  return (
    <Show when={slot?.enabled() ? slot : undefined}>
      {(slot) => <CommentCountPill slot={slot()} />}
    </Show>
  );
}

function CommentCountPill(props: { slot: BlockSlot }) {
  const { comments, setCommentState } = props.slot.document.state;
  const threads = createMemo(
    () => {
      const blockId = props.slot.blockId();
      return blockId ? openBlockThreads(comments.marks, blockId) : NO_THREADS;
    },
    NO_THREADS,
    {
      equals: (a, b) =>
        a.length === b.length &&
        a.every((thread, i) => thread.threadId === b[i]?.threadId),
    }
  );
  const count = () => threads().length;

  return (
    <Show when={count() > 0}>
      {/* The toolbar's opaque surface: a translucent button fades into a
      light picture under the dark theme. */}
      <div class="menu-surface light-mode:bg-panel rounded-full shadow-sm">
        <Button
          data-image-comment-count
          size="sm"
          variant="ghost"
          class="h-7 gap-1 rounded-full px-2 text-ink"
          aria-label={t('markdownImage.commentCount', { count: count() })}
          tooltip={t('markdownImage.commentCount', { count: count() })}
          onClick={(event: MouseEvent) => {
            event.stopPropagation();
            const [thread] = threads();
            if (thread) setCommentState('activeCommentThread', thread.threadId);
          }}
        >
          <ChatIcon class="size-4 shrink-0" />
          <span class="text-xs tabular-nums">{count()}</span>
        </Button>
      </div>
    </Show>
  );
}
