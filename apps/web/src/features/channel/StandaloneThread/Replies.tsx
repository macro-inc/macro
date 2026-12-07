import { createMessageTranslation } from '@app/features/message-translation/message-translation';
import { Telemetry } from '@macro-inc/observability';
import { cn } from '@ui';
import { createMemo, For, type ParentProps, Show } from 'solid-js';
import { Message, type MessageActions, type MessageData } from '../Message';
import { splitMessageContent } from '../Message/agent-session-link';
import { Thread } from '../Thread';
import { buildThreadReplyListMeta } from '../Thread/reply-list-meta';
import { ThreadReplyRail } from '../Thread/ThreadReplyRail';
import { buildMessageLink } from '../Thread/utils/message-actions';
import {
  getCollapsedRepliesCount,
  getThreadLatestReplyAt,
  getUniqueReplyUserIds,
} from '../Thread/utils/thread-reply-indicator-helpers';
import { useStandaloneThread } from './context';

type RepliesProps = ParentProps<{
  getMessageActions?: (message: MessageData) => MessageActions | undefined;
  onClickMessage?: (messageId: string, e: MouseEvent) => void;
  class?: string;
  showReplyButton?: boolean;
  /**
   * Always show Open in channel, Copy text and Copy link on each reply; Open
   * calls this.
   */
  onOpenMessage?: (messageId: string, e: MouseEvent) => void;
}>;

export function Replies(props: RepliesProps) {
  const ctx = useStandaloneThread();

  const listMetaByReplyId = createMemo(() =>
    buildThreadReplyListMeta(ctx.displayReplies())
  );

  const collapsedRepliesCount = () =>
    getCollapsedRepliesCount(
      ctx.parent()?.thread.reply_count ?? ctx.replies().length,
      ctx.displayReplies().length
    );

  const collapsedReplyUsers = () =>
    getUniqueReplyUserIds(ctx.replies().slice(ctx.displayReplies().length));

  const collapsedLatestReplyAt = () =>
    getThreadLatestReplyAt(ctx.parent()?.thread.latest_reply_at, ctx.replies());

  const shouldShowCollapsedIndicator = () =>
    !ctx.isReplying() && !ctx.isExpanded() && collapsedRepliesCount() > 0;

  const replyAction = () => {
    const parent = ctx.parent();
    if (!parent) return undefined;
    return props.getMessageActions?.(parent)?.onReply;
  };

  const shouldShowReplyButton = () =>
    !!props.showReplyButton &&
    ctx.hasReplies() &&
    !!replyAction() &&
    !ctx.isReplying() &&
    !shouldShowCollapsedIndicator();

  const hasTrailingRailTarget = () =>
    props.children !== undefined ||
    shouldShowCollapsedIndicator() ||
    shouldShowReplyButton();

  const finalReplyBranchIndex = createMemo(() => {
    const replies = ctx.displayReplies();
    for (let index = replies.length - 1; index >= 0; index -= 1) {
      if (!listMetaByReplyId()[replies[index].id]?.isGroupedWithPrevious) {
        return index;
      }
    }
    return -1;
  });

  return (
    <Show when={ctx.hasReplies() || ctx.isReplying()}>
      <div class="relative w-full">
        <Thread.RepliesBridgeRail />
        <Thread.RepliesContainer>
          <For each={ctx.displayReplies()}>
            {(reply, index) => {
              const replyMessage = () =>
                ({ ...reply, thread_id: ctx.messageId() }) as MessageData;
              const meta = () => listMetaByReplyId()[reply.id];
              const replyActions = () =>
                props.getMessageActions?.(replyMessage());
              const translation = createMessageTranslation({
                message: () => ({
                  ...replyMessage(),
                  content: splitMessageContent(replyMessage()).body,
                }),
                // The server translates the stored message; show its body as above.
                display: (content) =>
                  splitMessageContent({ ...replyMessage(), content }).body,
                enabled: () =>
                  replyMessage().parent?.type === 'channel' &&
                  !replyMessage().deleted_at,
              });
              return (
                <div class="relative">
                  <ThreadReplyRail
                    grouped={meta()?.isGroupedWithPrevious}
                    terminal={
                      !hasTrailingRailTarget() &&
                      index() >= finalReplyBranchIndex()
                    }
                  />
                  <Message.Root
                    message={replyMessage()}
                    actions={replyActions()}
                    onClick={
                      props.onClickMessage
                        ? (e: MouseEvent) => props.onClickMessage!(reply.id, e)
                        : undefined
                    }
                    class={props.class}
                  >
                    <Message.Layout
                      class={cn(
                        !meta()?.isGroupedWithPrevious &&
                          'pt-(--regular-message-padding-t)',
                        // A grouped row has no header: keep its text clear of
                        // the pinned actions, and keep it as tall as them so
                        // the actions of two short rows never overlap.
                        meta()?.isGroupedWithPrevious &&
                          props.onOpenMessage &&
                          'pr-28 min-h-10'
                      )}
                    >
                      <Message.Slot placement="icon">
                        <Message.SenderIcon
                          hidden={meta()?.isGroupedWithPrevious}
                        />
                      </Message.Slot>
                      <Show when={!meta()?.isGroupedWithPrevious}>
                        <Message.Slot
                          placement="header"
                          class="flex flex-col gap-0.5 min-w-0"
                        >
                          <div
                            class={cn(
                              'flex items-baseline gap-1.5 min-w-0',
                              props.onOpenMessage && 'pr-28'
                            )}
                          >
                            <Message.SenderName />
                            <Message.AgentBadge />
                            <Message.Timestamp class="shrink-0" />
                            <Message.Translation translation={translation} />
                            <Message.EditedIndicator class="shrink-0" />
                          </div>
                          <Message.FromPill />
                        </Message.Slot>
                      </Show>
                      <Message.Slot placement="content">
                        {/* A grouped reply has no header for the control, so
                            it sits beside the body, with the timestamp. */}
                        <Show
                          when={
                            meta()?.isGroupedWithPrevious &&
                            translation.visible()
                          }
                          fallback={
                            <Message.Content translation={translation} />
                          }
                        >
                          <div class="flex items-start gap-3 min-w-0">
                            <Message.Content
                              class="min-w-0 flex-1"
                              translation={translation}
                            />
                            <Message.Translation translation={translation}>
                              <Message.Timestamp />
                            </Message.Translation>
                          </div>
                        </Show>
                      </Message.Slot>
                      <Message.Slot
                        placement="footer"
                        class="flex flex-col min-w-0"
                      >
                        <Message.Attachments />
                        <Message.Reactions />
                      </Message.Slot>
                    </Message.Layout>
                    <Show when={replyActions()}>
                      <Message.ActionMenu translation={translation} />
                    </Show>
                    <Show when={props.onOpenMessage}>
                      {(onOpen) => (
                        <Message.PinnedActions
                          link={buildMessageLink(
                            ctx.channelId(),
                            reply.id,
                            ctx.messageId()
                          )}
                          onOpen={(e) => onOpen()(reply.id, e)}
                        />
                      )}
                    </Show>
                  </Message.Root>
                </div>
              );
            }}
          </For>
          {props.children}
          <Show
            when={shouldShowCollapsedIndicator() || shouldShowReplyButton()}
          >
            <Thread.ActionsFooter>
              <Show when={shouldShowCollapsedIndicator()}>
                <Thread.CollapsedIndicator
                  collapsedRepliesCount={collapsedRepliesCount()}
                  participants={collapsedReplyUsers()}
                  latestReplyAt={collapsedLatestReplyAt()}
                  onClick={() => ctx.setIsExpanded(true)}
                />
              </Show>
              <Show when={shouldShowReplyButton()}>
                <Thread.ReplyButton
                  getFocusTarget={() => null}
                  onClick={(event) => {
                    const parent = ctx.parent();
                    if (!parent) return;
                    Promise.resolve(
                      replyAction()?.({ message: parent, event })
                    ).catch((error) =>
                      Telemetry.error(error, { surface: 'channel-thread' })
                    );
                  }}
                  aria-label="Reply"
                />
              </Show>
            </Thread.ActionsFooter>
          </Show>
        </Thread.RepliesContainer>
        <Show when={shouldShowCollapsedIndicator() || shouldShowReplyButton()}>
          <Thread.TerminalRail />
        </Show>
      </div>
    </Show>
  );
}
