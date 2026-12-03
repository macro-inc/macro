import { EmailThreadLoadGate } from '@block-email/component/EmailThreadLoadGate';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { toEntityLoadError } from '@core/component/EntityLoadGate';
import { fireAndForget } from '@core/util/fireAndForget';
import { MessageReadVisibilityProvider } from '@notifications/components/MessageReadVisibility';
import { useThreadQuery } from '@queries/email/thread';
import { representativeThreadMessage } from '@queries/email/thread-subject';
import type { JSX } from 'solid-js';
import { displaySubject } from '../email-compose/core/subject-text';
import { EmailThread } from '../email-thread/email-thread';
import { createEmailThreadSource } from '../email-thread/queries/thread-source';
import type { FeedEmailThreadProps } from './context/notifications-feed-host';

/**
 * The thread view's frame on a card: as tall as its messages, up to a height
 * it scrolls within, so a long thread doesn't push the rest of the feed away.
 * The thread view fills the frame it is given, so the height is set here.
 */
export function InboxEmailThreadFrame(props: {
  ref?: (element: HTMLDivElement) => void;
  children: JSX.Element;
}) {
  return (
    <div
      ref={props.ref}
      tabIndex={-1}
      class="relative flex max-h-[min(48rem,80vh)] min-h-0 min-w-0 flex-col outline-none"
    >
      {props.children}
    </div>
  );
}

/**
 * An email thread on a card of the Notifications feed: the app's own thread
 * view over the thread's own query, as the email block composes it, without
 * the block's subject, tags, participants and toolbar, which the card's header
 * and rail stand for. Its messages, their reply actions and the reply composer
 * are the thread view's, so a draft left here is the thread's draft.
 *
 * While the card only shows the thread, nothing is marked read and no sender
 * is told their mail was opened: the load gate's read marker waits, mail that
 * arrives meanwhile isn't counted as seen, and the thread view loads no
 * read-receipt pixel and no remote image, until the reader opens the card's
 * row or works in the card.
 */
export function InboxEmailThread(props: FeedEmailThreadProps) {
  const threadId = () => props.threadId;
  const threadQuery = useThreadQuery(threadId, () => ({
    enabled: !!threadId(),
  }));
  const source = createEmailThreadSource(threadId, threadQuery);
  const notificationSource = useGlobalNotificationSource();

  // The thread's name where the thread view passes it on, as to an agent
  // asked to rewrite a draft; the card shows the subject itself.
  const title = () => {
    const thread = source.thread();
    if (!thread) return '';
    return displaySubject(
      representativeThreadMessage(thread.messages)?.subject
    );
  };

  let frame: HTMLDivElement | undefined;

  return (
    // Mail that arrives under a card the reader hasn't opened is unread too.
    <MessageReadVisibilityProvider held={() => !props.opened}>
      <div class="relative min-h-24 min-w-0">
        <EmailThreadLoadGate
          result={{
            data: source.thread,
            error: () =>
              threadQuery.isError
                ? toEntityLoadError(threadQuery.error)
                : undefined,
            isPending: () => threadQuery.isLoading,
          }}
          notificationSource={notificationSource}
          threadId={props.threadId}
          isLocalDraft={source.isLocalDraft()}
          holdRead={!props.opened}
          onRetry={() =>
            fireAndForget(threadQuery.refetch(), 'notifications-inbox')
          }
        >
          <EmailThread
            title={title()}
            hideSubject
            holdOpenSignals={!props.opened}
            threadId={threadId}
            source={source}
            host={{
              focusContainer: () => frame?.focus({ preventScroll: true }),
              // A card has no list to go back to: the thread stays where it is,
              // and the Notifications split keeps its history.
              returnToList: () => {},
            }}
            frame={(content) => (
              <InboxEmailThreadFrame
                ref={(element) => {
                  frame = element;
                }}
              >
                {content()}
              </InboxEmailThreadFrame>
            )}
          />
        </EmailThreadLoadGate>
      </div>
    </MessageReadVisibilityProvider>
  );
}
