import { EditableThread } from '@channel/StandaloneThread';
import {
  refreshMessageThreads,
  UntrackedMessagesProvider,
} from '@queries/messages/subscription';
import { useMessageTimelineByIdsQuery } from '@queries/messages/timeline';
import type { MessageParent } from '@service-storage/messages';
import { createEffect, on, Show } from 'solid-js';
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
 *
 * A thread whose first message can't be read renders nothing. The card shows
 * `fallback`, what the row's notifications say, until the message arrives,
 * and keeps it when the message never does.
 */
export function InboxMessageThread(props: FeedMessageThreadProps) {
  createEffect(
    on([() => props.channelId, () => props.revision], ([channelId]) =>
      refreshMessageThreads({ type: 'channel', id: channelId })
    )
  );

  const parent = (): MessageParent => ({
    type: 'channel',
    id: props.channelId,
  });
  // The thread's own read of its first message, under the same key: one
  // request serves both. A read that fails after the message arrived keeps
  // the message.
  const root = useMessageTimelineByIdsQuery(parent, () => [props.messageId]);
  const arrived = () => !root.isPending && (root.data?.length ?? 0) > 0;

  return (
    <UntrackedMessagesProvider value={true}>
      <Show when={arrived()} fallback={props.fallback}>
        <EditableThread
          channelId={props.channelId}
          messageId={props.messageId}
          expanded={props.expanded}
        />
      </Show>
    </UntrackedMessagesProvider>
  );
}
