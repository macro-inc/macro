import { MessageThreadById } from '@core/messages/MessageThread';
import { buildSimpleEntityUrl } from '@core/util/url';
import { MessageReadVisibilityProvider } from '@notifications/components/MessageReadVisibility';
import { documentCommentLocation } from '@notifications/document-comment-location';
import { refreshMessageThread } from '@queries/messages/subscription';
import { useDocumentAccessLevelQuery } from '@queries/storage/document-metadata';
import { UntrackedEntitiesProvider } from '@service-connection/untracked';
import { createEffect, on } from 'solid-js';
import type { FeedCommentThreadProps } from './context/notifications-feed-host';

/**
 * One comment thread of a document on a card of the Notifications feed: the
 * shared message thread the document's own margin shows, over the same cached
 * thread, with its reply input open. Who may reply, and who may remove
 * others' comments, is the reader's access to the document.
 *
 * A visible comment counts as seen in the document. Here it doesn't until the
 * reader opens the card's row or works in the card: the card holds the
 * thread's reads.
 *
 * A thread also tracks its document, which lists the reader among the
 * document's live viewers and counts as opening it. A card is in view long
 * before the reader opens the document, so here the thread is untracked: it
 * reads again as it mounts and whenever its row has news, in place of live
 * updates.
 */
export function InboxCommentThread(props: FeedCommentThreadProps) {
  const access = useDocumentAccessLevelQuery(() => props.document.id);
  // Guarded on its status: reading a pending query's data would suspend the
  // card.
  const level = () => (access.isSuccess ? access.data : undefined);
  const canComment = () =>
    level() === 'comment' || level() === 'edit' || level() === 'owner';

  createEffect(
    on(
      [() => props.document.id, () => props.threadId, () => props.revision],
      ([documentId, threadId, revision], previous) =>
        // The row's news restarts a read sent before it; a mount doesn't.
        refreshMessageThread({ type: 'document', id: documentId }, threadId, {
          restart: previous !== undefined && previous[2] !== revision,
        })
    )
  );

  return (
    <UntrackedEntitiesProvider value={() => true}>
      <MessageReadVisibilityProvider held={() => !props.opened}>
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
    </UntrackedEntitiesProvider>
  );
}
