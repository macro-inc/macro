import type { EmailMessage } from '@app/features/email-message/core/email-message';
import { createReadReceiptOpenRecorder } from '@app/features/email-message/core/read-receipt';
import { beginInteraction } from '@app/observability/flow';
import { FloatingInputLoader } from '@core/component/FloatingInputLoader';
import { fireAndForget } from '@core/util/fireAndForget';
import { useMessageReadVisibility } from '@notifications/components/MessageReadVisibility';
import { useRecordReadReceipt } from '@queries/email/read-receipts';
import {
  createEffect,
  createMemo,
  createSignal,
  Match,
  Show,
  Switch,
} from 'solid-js';
import type { EmailMessageAction } from '../../email-message/components/message-actions';
import { isPersonalMessage } from '../../email-message/core/is-personal-message';
import { EmailMessageView } from '../../email-message/views/email-message';
import { DraftReplyButton } from '../components/draft-reply-button';
import { DraftReplyPreview } from '../components/draft-reply-preview';
import { useEmailThreadState } from '../context/email-thread-state-context';
import { useEmailThreadViewContext } from '../context/email-thread-view-context';
import { draftPreviewText } from '../core/draft-preview';
import { discardReplyDraft } from '../primitives/discard-reply-draft';
import {
  offersReplyAll,
  openEmailReplyComposerForMessage,
} from '../primitives/reply-actions';
import {
  revealMessageAfterLayout,
  scrollFocusedCardIntoView,
} from '../primitives/scroll-to-message';
import { BottomReplyButtons } from './bottom-reply-buttons';
import { ThreadReplyInput } from './thread-reply-input';

interface MessageContainerProps {
  message: EmailMessage;
  isFirstMessage: boolean;
  isLastMessage: boolean;
  isSelected: boolean;
  allowHover: boolean;
  isExpanded: boolean;
  markdownDomRef?: (ref: HTMLDivElement) => void | HTMLDivElement;
}

export function MessageContainer(props: MessageContainerProps) {
  const {
    thread: threadContext,
    rendering,
    compose,
    draftReply,
  } = useEmailThreadViewContext();
  const isTouchDevice = threadContext.isTouch;
  const context = useEmailThreadState();
  const [receiptElement, setReceiptElement] = createSignal<HTMLElement>();
  const receiptVisible = useMessageReadVisibility(
    receiptElement,
    () => props.message.db_id
  );
  const recordReceipt = useRecordReadReceipt();
  const observeReceipt = createReadReceiptOpenRecorder((messageId) => {
    fireAndForget(
      (async () => {
        const interaction = beginInteraction('email.receipt_open', {
          attributes: {
            'message.id': messageId,
            'thread.id': props.message.thread_db_id,
          },
        });
        try {
          await recordReceipt.mutateAsync({
            threadId: props.message.thread_db_id,
            messageId,
            parentSpan: interaction.span,
          });
        } catch (error) {
          interaction.span.error(error);
          throw error;
        } finally {
          interaction.end();
        }
      })(),
      'email-receipt-open'
    );
  });
  createEffect(() =>
    observeReceipt({
      messageId: props.message.db_id,
      expanded: props.isExpanded,
      visible: receiptVisible(),
      present: threadContext.present?.() ?? true,
      eligible: rendering.showReadReceiptPixel?.(props.message) ?? false,
    })
  );
  const draftChild = createMemo(() => {
    if (!props.message.db_id) return undefined;
    const draft = context.drafts.getDraftForMessage(props.message.db_id);
    if (!draft) return undefined;
    return draft;
  });

  const [showReplyInternal, setShowReplyInternal] =
    createSignal<boolean>(false);

  const showReply = () =>
    showReplyInternal() ||
    context.messages.sameMessage(
      context.messages.replyingToMessageId(),
      props.message.db_id
    ) ||
    context.messages.bottomReplyOpenOn(props.message.db_id);

  // An open reply stays with its message when Undo makes it the last card.
  const showInlineReplyInput = createMemo(
    () => !isTouchDevice() && (showReply() || !!draftChild())
  );

  const showDesktopLastReplyControls = createMemo(
    () =>
      props.isLastMessage &&
      !!props.message.db_id &&
      !isTouchDevice() &&
      context.drafts.initialDraftsSettled()
  );

  // Touch replies open full screen, so a saved one shows as a card at the end
  // of the message it answers, where desktop has its inline composer; opening
  // the thread never opens it.
  // The thread keeps a draft a later read drops, so a draft discarded in
  // another tab or split leaves its card by its own id.
  const touchDraft = () => {
    if (!isTouchDevice() || !context.permissions().canReply) return undefined;
    const draft = draftChild();
    return draft && !threadContext.source.discardedDrafts?.().has(draft.db_id)
      ? draft
      : undefined;
  };

  const [deletingDraft, setDeletingDraft] = createSignal(false);
  const deleteTouchDraft = async () => {
    const draft = touchDraft();
    const messageId = props.message.db_id;
    if (!draft || !messageId || deletingDraft()) return;
    setDeletingDraft(true);
    await discardReplyDraft(
      {
        drafts: compose.drafts,
        notices: compose.notices,
        forget: context.drafts.deleteDraftForMessage,
        refresh: context.query.refetch,
      },
      messageId,
      draft,
      draft.db_id ? context.drafts.localVersion(draft.db_id) : undefined
    );
    setDeletingDraft(false);
  };

  // Without one, Draft reply takes that place on the last message, as it ends
  // the desktop Reply… bar there.
  const touchDraftReply = () => {
    if (!isTouchDevice() || !props.isLastMessage || touchDraft()) return;
    if (!context.permissions().canReply) return;
    if (!context.drafts.initialDraftsSettled()) return;
    return draftReply?.available() ? draftReply : undefined;
  };

  // A message the reader folded keeps its reply, open or saved, under the
  // folded row; the fold a send below it makes closes the reply as before.
  const foldedByReader = () =>
    !!props.message.db_id &&
    context.messages.expandedBodyIds[props.message.db_id] === false;
  const showsReply = () => props.isExpanded || foldedByReader();

  const showInlineReplyArea = createMemo(
    () =>
      context.permissions().canReply &&
      ((showsReply() && showInlineReplyInput()) ||
        (props.isExpanded && showDesktopLastReplyControls()))
  );

  const setShowReply = (value: boolean | ((prev: boolean) => boolean)) => {
    const newValue =
      typeof value === 'function' ? value(showReplyInternal()) : value;
    setShowReplyInternal(newValue);
    if (
      !newValue &&
      context.messages.sameMessage(
        context.messages.replyingToMessageId(),
        props.message.db_id
      )
    ) {
      context.messages.setReplyingToMessageId(undefined);
    }
    // The last message's actions also control the bottom Reply… bar.
    if (props.isLastMessage) {
      context.messages.setBottomReplyOpen(newValue);
    } else if (!newValue) {
      context.messages.closeBottomReplyOn(props.message.db_id);
    }
  };

  const hiddenActions = () => {
    const hidden: EmailMessageAction[] = [];
    const showReplyAll = offersReplyAll(
      props.message,
      threadContext.viewerEmail(),
      compose.accounts.inboxes(),
      compose.accounts.primaryId()
    );
    if (!showReplyAll) hidden.push('reply-all');
    if (!context.permissions().isOwner) hidden.push('forward');
    return hidden;
  };

  // The card selects itself; expanding is the collapsed row's extra behaviour.
  const handleExpand = () => {
    const messageId = props.message.db_id;
    if (!messageId) return;
    context.messages.setExpandedBodyId(messageId, true);
    revealMessageAfterLayout(
      messageId,
      context.messages.list(),
      context.messagesListRef()
    );
  };

  return (
    <EmailMessageView
      message={props.message}
      renderInvitation={rendering.renderInvitation}
      renderAvatar={rendering.renderAvatar}
      renderOperation={rendering.renderOperation}
      readReceipt={rendering.readReceipt?.(props.message)}
      showReadReceiptPixel={false}
      onExpandedBodyElement={setReceiptElement}
      viewerEmail={threadContext.viewerEmail()}
      isTouch={threadContext.isTouch()}
      isPersonal={isPersonalMessage(
        props.message,
        threadContext.viewerEmail(),
        context.messages.personalSenders()
      )}
      showFullContent={props.isFirstMessage}
      isSelected={props.isSelected}
      allowHover={props.allowHover}
      isExpanded={props.isExpanded}
      aboveSentReply={context.messages.aboveSentReply(props.message)}
      onExpand={handleExpand}
      onExpandedChange={(expanded) =>
        context.messages.setExpandedBodyId(props.message.db_id, expanded)
      }
      onSelect={() => context.messages.setFocused(props.message.db_id)}
      onHover={() =>
        context.messages.setHovered({
          kind: 'message',
          id: props.message.db_id,
        })
      }
      onUnhover={() => {
        const hovered = context.messages.hovered();
        if (hovered?.kind === 'message' && hovered.id === props.message.db_id)
          context.messages.setHovered(undefined);
      }}
      onFocus={scrollFocusedCardIntoView}
      onOpenAttachment={rendering.openAttachment}
      onDownloadAttachment={rendering.downloadAttachment}
      hiddenActions={hiddenActions()}
      onReply={
        context.permissions().canReply
          ? (replyType) =>
              openEmailReplyComposerForMessage({
                ctx: context,
                message: props.message,
                replyType,
                isLastMessage: props.isLastMessage,
                setShowReply,
                isTouch: threadContext.isTouch(),
              })
          : undefined
      }
      reply={
        <>
          <Switch>
            <Match when={showsReply() && touchDraft()}>
              {(draft) => (
                <div class="-mx-4 mt-3 border-t border-edge-muted">
                  <div class="px-4">
                    <DraftReplyPreview
                      text={draftPreviewText(draft())}
                      deleting={deletingDraft()}
                      onDelete={() =>
                        fireAndForget(deleteTouchDraft(), 'email-thread')
                      }
                      onOpen={() => {
                        // A draft being deleted no longer opens.
                        if (deletingDraft()) return;
                        const messageId = props.message.db_id;
                        if (messageId)
                          context.mobileReplyComposer.openForMessage(messageId);
                      }}
                    />
                  </div>
                  <Show when={draft().db_id} keyed>
                    {(draftId) => {
                      return rendering.renderDraftOrigin?.(draftId, {
                        onRewrite: () => {
                          const messageId = props.message.db_id;
                          if (messageId)
                            context.mobileReplyComposer.openForMessage(
                              messageId,
                              true
                            );
                        },
                      });
                    }}
                  </Show>
                </div>
              )}
            </Match>
            <Match when={props.isExpanded && touchDraftReply()}>
              {(capability) => (
                <div class="-mx-4 mt-3 flex min-h-11 items-center border-t border-edge-muted px-1.5 py-1">
                  <DraftReplyButton draftReply={capability()} />
                </div>
              )}
            </Match>
          </Switch>
          <Show when={showInlineReplyArea()}>
            <div class="relative -mx-4 mb-0 border-t border-edge-frame mt-4">
              <Show when={props.isLastMessage && !isTouchDevice()}>
                <FloatingInputLoader
                  isLoading={context.query.isFetching}
                  loadingText="Loading messages"
                />
              </Show>
              <div class="px-4">
                <Switch>
                  <Match when={showInlineReplyInput()}>
                    <ThreadReplyInput
                      replyingTo={() => props.message}
                      setShowReply={setShowReply}
                      draft={draftChild()}
                      markdownDomRef={
                        props.isLastMessage ? props.markdownDomRef : undefined
                      }
                      unframed
                    />
                  </Match>
                  <Match when={props.isLastMessage && !isTouchDevice()}>
                    <BottomReplyButtons lastMessage={props.message} />
                  </Match>
                </Switch>
              </div>
            </div>
          </Show>
        </>
      }
    />
  );
}
