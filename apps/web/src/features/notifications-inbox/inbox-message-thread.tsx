import { EditableThread } from '@channel/StandaloneThread';
import {
  refreshMessageThreads,
  UntrackedMessagesProvider,
} from '@queries/messages/subscription';
import { createEffect, on } from 'solid-js';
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
  createEffect(
    on([() => props.channelId, () => props.revision], ([channelId]) =>
      refreshMessageThreads({ type: 'channel', id: channelId })
    )
  );

  return (
    <UntrackedMessagesProvider value={true}>
      <EditableThread channelId={props.channelId} messageId={props.messageId} />
    </UntrackedMessagesProvider>
  );
}
