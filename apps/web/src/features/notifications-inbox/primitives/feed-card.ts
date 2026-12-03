import {
  type ChannelPlaceContent,
  channelPlace,
} from '@notifications/channel-place';
import { getChannelNotificationParams } from '@notifications/notification-navigation';
import type { UnifiedNotification } from '@notifications/types';
import { match } from 'ts-pattern';
import type { FeedCommentDocument } from '../context/notifications-feed-host';
import type {
  NotificationInboxRow,
  NotificationsInboxContext,
} from '../context/notifications-inbox-context';
import type { InboxStackItem } from '../core/inbox-row';
import { describeStackItem } from './describe-row';
import { rowChannelName } from './row-entity';

/** A row of channel messages: its conversation, and the messages it is about. */
type FeedConversation = {
  channelId: string;
  /**
   * The top-level message of each notification, oldest first, once each: a
   * notification inside a thread stands for its thread's first message.
   */
  rootIds: readonly string[];
  /**
   * The ones among them a notification is a reply to: their threads show
   * every reply, or the reply the row is about could stay folded away.
   */
  repliedRootIds: readonly string[];
};

/** A row of comments on a document: the document, and the threads it names. */
type FeedCommentThreads = {
  document: FeedCommentDocument;
  /** The first comment of each thread, oldest first, once each. */
  threadIds: readonly string[];
};

/** What a row's card is made of. */
type FeedCardBody =
  | ({ kind: 'conversation' } & FeedConversation)
  | { kind: 'email'; threadId: string }
  | ({ kind: 'comments' } & FeedCommentThreads)
  | { kind: 'pull_request'; foreignEntityId: string }
  | { kind: 'agent_session'; sessionId: string }
  /** A Markdown document or task, which its card shows itself. */
  | { kind: 'document'; document: FeedCommentDocument }
  /** What the row's notifications say, as text. */
  | { kind: 'notifications' };

/** One notification on a card: what its stack item says, and who sent it. */
type FeedCardLine = InboxStackItem & {
  notification: UnifiedNotification;
};

type Names = Pick<NotificationsInboxContext, 'userName' | 'senderName'>;

/** The ids, without repeats and without the notifications that named none. */
const distinct = (ids: readonly (string | undefined)[]) => [
  ...new Set(ids.filter((id) => id !== undefined)),
];

/** A row's notifications, oldest first, as a conversation reads. */
const oldestFirst = (row: NotificationInboxRow) =>
  [...row.content.notifications].reverse();

/**
 * The top-level message a channel notification stands for on its row's card,
 * and whether the notification is a reply inside that message's thread. A
 * thread row is about its thread alone.
 */
function threadRoot(
  row: NotificationInboxRow,
  notification: UnifiedNotification
): { rootId: string; isReply: boolean } | undefined {
  const { messageId, threadId } = getChannelNotificationParams(notification);
  const rootId =
    row.type === 'channel_thread' && row.threadId
      ? row.threadId
      : (threadId ?? messageId);
  if (rootId === undefined) return undefined;
  return { rootId, isReply: messageId !== undefined && messageId !== rootId };
}

/** The top-level message a notification stands for on its row's card. */
export function feedThreadRoot(
  row: NotificationInboxRow,
  notification: UnifiedNotification
): string | undefined {
  return threadRoot(row, notification)?.rootId;
}

/**
 * The conversation a row of channel messages is about; any other row has
 * none. A thread row is about its thread alone, and every other row about the
 * top-level message of each of its notifications.
 */
export function feedConversation(
  row: NotificationInboxRow
): FeedConversation | undefined {
  const entity = row.content.entity;
  if (entity.type !== 'channel') return undefined;

  // A thread row is its thread's replies, whatever its notifications loaded.
  if (row.type === 'channel_thread' && row.threadId) {
    return {
      channelId: entity.id,
      rootIds: [row.threadId],
      repliedRootIds: [row.threadId],
    };
  }

  if (
    row.type !== 'channel_messages' &&
    row.type !== 'channel_thread' &&
    row.type !== 'channel_mention'
  ) {
    return undefined;
  }

  const roots = oldestFirst(row).map((notification) =>
    threadRoot(row, notification)
  );
  return {
    channelId: entity.id,
    rootIds: distinct(roots.map((root) => root?.rootId)),
    repliedRootIds: distinct(
      roots.map((root) => (root?.isReply ? root.rootId : undefined))
    ),
  };
}

/** Whether a notification is one of a comment on a document. */
const isComment = (notification: UnifiedNotification) =>
  match(notification.notification_metadata.tag)
    .with(
      'commented_on_document',
      'replied_to_document_comment_thread',
      'mentioned_in_document_comment',
      () => true
    )
    .otherwise(() => false);

/**
 * The thread a comment notification is in, named by its first comment, which
 * is a message. Comments older than messages are numbered instead, and no
 * message thread can be read by a number.
 */
function commentThread(notification: UnifiedNotification): string | undefined {
  const threadId = match(notification.notification_metadata)
    .with(
      { tag: 'commented_on_document' },
      { tag: 'replied_to_document_comment_thread' },
      { tag: 'mentioned_in_document_comment' },
      (metadata) => metadata.content.threadId
    )
    .otherwise(() => undefined);
  if (typeof threadId !== 'string' || /^\d+$/.test(threadId)) return undefined;
  return threadId;
}

/**
 * The comment threads a row is about, when it is a row of comments on a
 * Markdown document; any other row has none. So has a row with a comment
 * whose thread can't be read as messages: its card keeps what the comments
 * say as text, all of them.
 */
export function feedCommentThreads(
  row: NotificationInboxRow
): FeedCommentThreads | undefined {
  const entity = row.content.entity;
  if (entity.type !== 'document' || entity.fileType !== 'md') return undefined;

  const comments = oldestFirst(row).filter(isComment);
  const threads = comments.map(commentThread);
  if (threads.length === 0 || threads.includes(undefined)) return undefined;

  const document = {
    id: entity.id,
    fileType: entity.fileType,
    subType: entity.subType,
  };
  return { document, threadIds: distinct(threads) };
}

/**
 * What a row's card shows: a conversation's own messages, an email's own
 * thread, a document's own comment threads, a pull request, an agent
 * session, the Markdown document or task itself, or, for every other kind of
 * row, what its notifications say.
 */
export function feedCardBody(row: NotificationInboxRow): FeedCardBody {
  const conversation = feedConversation(row);
  if (conversation) return { kind: 'conversation', ...conversation };

  const entity = row.content.entity;
  if (row.type === 'email' && entity.type === 'email') {
    return { kind: 'email', threadId: entity.id };
  }

  const comments = feedCommentThreads(row);
  if (comments) return { kind: 'comments', ...comments };

  if (
    entity.type === 'foreign' &&
    entity.foreignSource === 'github_pull_request'
  ) {
    return { kind: 'pull_request', foreignEntityId: entity.id };
  }
  if (entity.type === 'agent_session') {
    return { kind: 'agent_session', sessionId: entity.id };
  }
  // A row of comments whose threads can't be read keeps their text, as a
  // comment's card shows no document.
  const aboutComments = row.content.notifications.some(isComment);
  if (
    entity.type === 'document' &&
    entity.fileType === 'md' &&
    !aboutComments
  ) {
    const document = {
      id: entity.id,
      fileType: entity.fileType,
      subType: entity.subType,
    };
    return { kind: 'document', document };
  }

  return { kind: 'notifications' };
}

/**
 * Whether a row's card is all that shows it, so showing it mounts and claims
 * no block. Every card is but a document's or task's: showing that row puts
 * the document's editor in its card, which the view's preview claim holds,
 * since a tab mounts a document once.
 */
export function feedShownByCard(row: NotificationInboxRow): boolean {
  return feedCardBody(row).kind !== 'document';
}

/**
 * Who a message written on a row's card reaches, as the row names its place:
 * a channel as `#name`, a group chat by its people, a direct message by its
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
  return oldestFirst(row).map((notification) => ({
    ...describeStackItem(row, notification, names),
    notification,
  }));
}

/** Notifications the row stands for beyond the ones it loaded. */
export function feedEarlierCount(row: NotificationInboxRow): number {
  return Math.max(0, row.count - row.content.notifications.length);
}
