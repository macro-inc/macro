import {
  type ChannelPlaceContent,
  channelPlace,
} from '@notifications/channel-place';
import type { UnifiedNotification } from '@notifications/types';
import type {
  NotificationInboxRow,
  NotificationsInboxContext,
} from '../context/notifications-inbox-context';
import type { InboxStackItem } from '../core/inbox-row';
import { describeStackItem } from './describe-row';
import { rowChannelName } from './row-entity';

/** Where a reply written on a row's card goes. */
export type FeedReplyTarget = {
  channelId: string;
  /** The thread it joins; without one it is a message in the channel. */
  threadId?: string;
};

/** One notification on a card: what its stack item says, and who sent it. */
type FeedCardLine = InboxStackItem & {
  notification: UnifiedNotification;
};

type Names = Pick<NotificationsInboxContext, 'userName' | 'senderName'>;

/** The thread a mention sits in, when it is a reply and not a top-level message. */
function mentionThread(row: NotificationInboxRow): string | undefined {
  const metadata = row.content.notifications[0]?.notification_metadata;
  if (metadata?.tag !== 'channel_mention') return undefined;

  const { messageId, threadId } = metadata.content;
  if (!threadId || threadId === messageId) return undefined;
  return threadId;
}

/**
 * The conversation a row's card answers in, for a row of channel messages; any
 * other row has no reply box. A thread row answers in its thread, a mention
 * inside a thread in that thread, and everything else in the channel.
 */
export function feedReplyTarget(
  row: NotificationInboxRow
): FeedReplyTarget | undefined {
  const entity = row.content.entity;
  if (entity.type !== 'channel') return undefined;

  if (row.type === 'channel_messages') return { channelId: entity.id };
  if (row.type === 'channel_thread') {
    return { channelId: entity.id, threadId: row.threadId };
  }
  if (row.type === 'channel_mention') {
    return {
      channelId: entity.id,
      threadId: row.threadId ?? mentionThread(row),
    };
  }
  return undefined;
}

/**
 * Who a reply written on a row's card reaches, as the row names its place: a
 * channel as `#name`, a group chat by its people, a direct message by its
 * person.
 */
export function feedReplyName(row: NotificationInboxRow): string | undefined {
  const content = row.content.notifications[0]?.notification_metadata.content;
  const place = content && channelPlace(content as ChannelPlaceContent);
  return place ?? rowChannelName(row);
}

/**
 * A row's notifications as its card lists them: oldest first, as a
 * conversation reads, each as the row's unfolded stack describes it.
 */
export function feedCardLines(
  row: NotificationInboxRow,
  names: Names
): FeedCardLine[] {
  return row.content.notifications
    .map((notification) => ({
      ...describeStackItem(row, notification, names),
      notification,
    }))
    .reverse();
}

/** Notifications the row stands for beyond the ones it loaded. */
export function feedEarlierCount(row: NotificationInboxRow): number {
  return Math.max(0, row.count - row.content.notifications.length);
}
