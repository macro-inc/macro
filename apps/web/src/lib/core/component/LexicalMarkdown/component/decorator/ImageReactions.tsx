import { t } from '@app/lib/i18n';
import { type BlockSlot, useBlockSlot } from '@block-md/comments/blockSlot';
import { EmojiReactionPopover } from '@channel/Message/EmojiReactionPopover';
import { ReactionChip } from '@channel/Message/ReactionChip';
import { OPEN_BLOCK_REACTION_PICKER_COMMAND } from '@core/component/LexicalMarkdown/plugins/comments/commentPlugin';
import { useUserId } from '@core/context/user';
import SmileyIcon from '@icon/system/regular/smiley.svg';
import { Telemetry } from '@macro-inc/observability';
import {
  useDocumentBlockReactionMutation,
  useDocumentBlockReactions,
} from '@queries/block-reactions/reactions';
import type { DocumentBlockReactions } from '@service-storage/generated/schemas/documentBlockReactions';
import { COMMAND_PRIORITY_EDITOR, type NodeKey } from 'lexical';
import { createMemo, createSignal, For, onCleanup, Show } from 'solid-js';

export type ImageReactionsProps = {
  /** The image node the reactions are on. */
  nodeKey: NodeKey;
  /** Whether the person can edit the document (not only comment). */
  canEdit: boolean;
};

const NO_REACTIONS: DocumentBlockReactions['reactions'] = [];

/**
 * Slot for the image's reaction chips. The image renders it in the flow right
 * under the picture, at its left edge; it owns its own top spacing and
 * renders nothing when there are no reactions.
 */
export function ImageReactions(props: ImageReactionsProps) {
  const slot = useBlockSlot(() => props.nodeKey);
  return (
    <Show when={slot}>
      {(slot) => <ReactionRow slot={slot()} nodeKey={props.nodeKey} />}
    </Show>
  );
}

function ReactionRow(props: { slot: BlockSlot; nodeKey: NodeKey }) {
  const { document, editor, blockId, canComment } = props.slot;
  const userId = useUserId();
  const { reactions } = useDocumentBlockReactions(document.documentId);
  const mutation = useDocumentBlockReactionMutation(document.documentId);
  // The toolbar's React button opens the picker here: the toolbar closes
  // when the pointer moves into the picker, and this row stays.
  const [pickerOpen, setPickerOpen] = createSignal(false);

  onCleanup(
    editor.registerCommand(
      OPEN_BLOCK_REACTION_PICKER_COMMAND,
      (nodeKey) => {
        if (nodeKey !== props.nodeKey || !canComment() || !blockId())
          return false;
        setPickerOpen(true);
        return true;
      },
      COMMAND_PRIORITY_EDITOR
    )
  );

  const groups = createMemo(() => {
    const id = blockId();
    if (!id) return NO_REACTIONS;
    return (
      reactions().find((block) => block.block_id === id)?.reactions ??
      NO_REACTIONS
    );
  });

  const react = (emoji: string, add: boolean) => {
    const id = blockId();
    if (!id || !canComment()) return;
    mutation.mutate({
      kind: 'reaction',
      blockId: id,
      emoji,
      add,
      traceContext: Telemetry.captureContext(),
    });
  };

  return (
    <Show when={groups().length > 0 || pickerOpen()}>
      <div
        data-image-reactions
        data-lexical-interactive
        role="group"
        aria-label={t('markdownImage.reactions')}
        // A fixed row height, so chips arriving or an emoji font loading
        // don't move the text below.
        class="mt-1.5 flex min-h-7 flex-row flex-wrap items-center gap-1"
      >
        <For each={groups()}>
          {(group) => {
            const reacted = () => {
              const id = userId();
              return !!id && group.users.includes(id);
            };
            return (
              <ReactionChip
                emoji={group.emoji}
                count={group.count}
                users={group.users}
                currentUserId={userId() ?? undefined}
                selected={reacted()}
                interactive={canComment()}
                onClick={() => react(group.emoji, !reacted())}
              />
            );
          }}
        </For>
        <Show when={canComment()}>
          <EmojiReactionPopover
            placement="bottom"
            open={pickerOpen()}
            onOpenChange={setPickerOpen}
            onEmojiSelect={(emoji) => react(emoji, true)}
            trigger={<SmileyIcon class="size-4 shrink-0" />}
            triggerProps={{
              size: 'icon-sm',
              tooltip: t('markdownImage.addReaction'),
              variant: 'secondary',
              class: 'rounded-full h-7 min-w-7',
              'aria-label': t('markdownImage.addReaction'),
              onClick: (event: MouseEvent) => event.stopPropagation(),
            }}
          />
        </Show>
      </div>
    </Show>
  );
}
