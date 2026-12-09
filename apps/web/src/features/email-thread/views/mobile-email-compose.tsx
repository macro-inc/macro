import { FloatingInputLoader } from '@core/component/FloatingInputLoader';
import { Dialog } from '@ui';
import { createMemo, onCleanup, Show } from 'solid-js';
import { useEmailThreadState } from '../context/email-thread-state-context';
import { ThreadReplyInput } from './thread-reply-input';

export function MobileEmailCompose(props: {
  markdownDomRef?: (ref: HTMLDivElement) => void | HTMLDivElement;
}) {
  const context = useEmailThreadState();

  const replyInfo = createMemo(() => {
    const messageId = context.mobileReplyComposer.messageId();
    if (!messageId || !context.permissions().canReply) return;

    const id = context.messages.shownAs(messageId) ?? messageId;
    const replyingTo = context.messages
      .unfiltered()
      .find((message) => message.db_id === id && !message.is_draft);
    if (!replyingTo?.db_id) return;

    return {
      replyingTo,
      draft: context.drafts.getDraftForMessage(replyingTo.db_id),
    };
  });

  // Undo reads the reply's target after Send closed this composer, when the
  // <Show>'s own accessor would throw a stale read.
  const replyingTo = () => replyInfo()?.replyingTo;

  const setComposerOpen = (open: boolean) => {
    if (open) {
      // A composer Send closed has no message left to open on; opening
      // without one would only hide the reply bar.
      if (context.mobileReplyComposer.messageId())
        context.mobileReplyComposer.setOpen(true);
      return;
    }

    context.mobileReplyComposer.close();
    context.messages.setBottomReplyOpen(false);
  };

  let requestClose = () => setComposerOpen(false);

  return (
    <Show when={replyInfo()}>
      {(_info) => (
        <Dialog
          fullscreen
          open={context.mobileReplyComposer.open()}
          onOpenChange={(open) =>
            open ? setComposerOpen(true) : requestClose()
          }
          onEscapeKeyDown={(event) => {
            if (event.defaultPrevented) return;
            event.preventDefault();
            requestClose();
          }}
          class="flex flex-col overflow-hidden bg-surface text-ink"
        >
          <Dialog.Title class="sr-only">Reply composer</Dialog.Title>
          <div class="relative flex min-h-0 flex-1 flex-col">
            <FloatingInputLoader
              isLoading={context.query.isFetching}
              loadingText="Loading messages"
            />
            <ThreadReplyInput
              replyingTo={replyingTo}
              draft={replyInfo()?.draft}
              rewriteInitially={context.mobileReplyComposer.rewrite()}
              setShowReply={(value) => {
                const next =
                  typeof value === 'function'
                    ? value(context.mobileReplyComposer.open())
                    : value;
                setComposerOpen(next);
                return next;
              }}
              markdownDomRef={props.markdownDomRef}
              unframed
              mobileCompose={{
                onClose: () => setComposerOpen(false),
                registerClose: (handler) => {
                  requestClose = handler;
                  onCleanup(() => {
                    requestClose = () => setComposerOpen(false);
                  });
                },
              }}
            />
          </div>
        </Dialog>
      )}
    </Show>
  );
}
