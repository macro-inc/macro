import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import { EditableThread } from '@channel/StandaloneThread';
import { refreshMessageThread } from '@queries/messages/subscription';
import { useThreadRepliesQuery } from '@queries/messages/thread-replies';
import { useMessageTimelineByIdsQuery } from '@queries/messages/timeline';
import { UntrackedEntitiesProvider } from '@service-connection/untracked';
import type { MessageParent } from '@service-storage/messages';
import { createEffect, Match, on, Switch } from 'solid-js';
import type { FeedMessageThreadProps } from './context/notifications-feed-host';

/**
 * One message of a channel on a card of the Notifications feed: the channel's
 * standalone thread, with the message's reactions, its replies, its actions
 * and the thread's own reply input. It marks nothing read.
 *
 * A thread tracks its channel wherever else it is shown, which lists the
 * reader among the channel's live viewers and counts as opening it. A card is
 * in view long before the reader opens anything, so here the thread is
 * untracked. It gets no live updates in exchange: it reads again as it mounts,
 * as a tracked one does, and whenever its row has news.
 */
export function InboxMessageThread(props: FeedMessageThreadProps) {
  return (
    <UntrackedEntitiesProvider value={() => true}>
      <LoadedMessageThread {...props} />
    </UntrackedEntitiesProvider>
  );
}

/**
 * The thread shows once its first message and, when it has replies, all of
 * them are in. Mounted earlier, it suspends on its replies and draws nothing
 * until they land, so the card would shrink and then grow; a message-sized
 * placeholder stands in until it can draw once. A thread whose
 * first message can't be read renders nothing, so the card keeps `fallback`,
 * what the row's notifications say, in its place.
 */
function LoadedMessageThread(props: FeedMessageThreadProps) {
  createEffect(
    on(
      [() => props.channelId, () => props.messageId, () => props.revision],
      ([channelId, messageId, revision], previous) =>
        // The row's news restarts a read sent before it; a mount doesn't.
        refreshMessageThread({ type: 'channel', id: channelId }, messageId, {
          restart: previous !== undefined && previous[2] !== revision,
        })
    )
  );

  const parent = (): MessageParent => ({
    type: 'channel',
    id: props.channelId,
  });
  // The thread's own reads, under the same keys: one request serves both. A
  // read that fails after the message arrived keeps the message.
  const root = useMessageTimelineByIdsQuery(parent, () => [props.messageId]);
  // Read only once settled: a pending query's data suspends the card.
  const message = () => (root.isPending ? undefined : root.data?.[0]);
  const hasReplies = () => (message()?.thread.reply_count ?? 0) > 0;
  const replies = useThreadRepliesQuery(
    parent,
    () => props.messageId,
    hasReplies
  );
  // A failed read of the replies leaves the thread to show the ones its
  // message carries.
  const loading = () => root.isPending || (hasReplies() && replies.isPending);

  return (
    <Switch>
      <Match when={loading()}>
        <ListSkeleton.Root
          label={t('notificationsInbox.feedMessageLoading')}
          class="py-1.5"
        >
          <div class="flex gap-2.5">
            <ListSkeleton.Bar class="size-8 shrink-0 rounded-full" />
            <div class="flex min-w-0 flex-1 flex-col gap-2 pt-1">
              <ListSkeleton.Bar class="h-3 w-1/4" />
              <ListSkeleton.Bar class="w-3/4" />
            </div>
          </div>
        </ListSkeleton.Root>
      </Match>
      <Match when={!message()}>{props.fallback}</Match>
      <Match when={message()}>
        <EditableThread
          channelId={props.channelId}
          messageId={props.messageId}
          expanded={props.expanded}
        />
      </Match>
    </Switch>
  );
}
