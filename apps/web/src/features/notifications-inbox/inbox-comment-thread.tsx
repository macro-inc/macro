import { MessageThreadById } from '@core/messages/MessageThread';
import { buildSimpleEntityUrl } from '@core/util/url';
import { MessageReadVisibilityProvider } from '@notifications/components/MessageReadVisibility';
import { documentCommentLocation } from '@notifications/document-comment-location';
import { useDocumentAccessLevelQuery } from '@queries/storage/document-metadata';
import type { FeedCommentThreadProps } from './context/notifications-feed-host';

/**
 * One comment thread of a document on a card of the Notifications feed: the
 * shared message thread the document's own margin shows, over the same cached
 * thread, with its reply input open. Who may reply, and who may remove
 * others' comments, is the reader's access to the document.
 *
 * A visible comment counts as seen in the document. Here it doesn't until the
 * card's row is shown: the card holds the thread's reads.
 */
export function InboxCommentThread(props: FeedCommentThreadProps) {
  const access = useDocumentAccessLevelQuery(() => props.document.id);
  // Guarded on its status: reading a pending query's data would suspend the
  // card.
  const level = () => (access.isSuccess ? access.data : undefined);
  const canComment = () =>
    level() === 'comment' || level() === 'edit' || level() === 'owner';

  return (
    <MessageReadVisibilityProvider held={() => !props.shown}>
      {/* A thread centers itself in the channel's message column; as wide as
        that column at most, it starts at the card's edge like the rest. */}
      <div class="w-full max-w-[920px]">
        <MessageThreadById
          parent={{ type: 'document', id: props.document.id }}
          rootId={props.threadId}
          canWrite={canComment()}
          canModerate={level() === 'owner'}
          monorail
          replying
          buildLink={(message) => {
            const location = documentCommentLocation(
              message.id,
              props.document
            );
            return buildSimpleEntityUrl(
              { type: location.blockName, id: props.document.id },
              location.params
            );
          }}
        />
      </div>
    </MessageReadVisibilityProvider>
  );
}
