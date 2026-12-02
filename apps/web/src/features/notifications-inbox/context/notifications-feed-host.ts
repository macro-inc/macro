import type { EntityData } from '@entity';
import type { NotificationMuteMenuProps } from '@notifications/components/NotificationMuteMenu';
import type { Component } from 'solid-js';

export type FeedReplyComposerProps = {
  channelId: string;
  /** The thread a reply joins; without one it is a message in the channel. */
  threadId?: string;
  placeholder: string;
  /** The mounted composer, so opening its row can put the keyboard in it. */
  onReady: (composer: { focus: () => void }) => void;
  /** The id of a message the server accepted. */
  onSent: (messageId: string) => void;
  /** Esc with nothing left to close in the composer. */
  onEscape: () => void;
};

export type FeedMessageThreadProps = {
  channelId: string;
  /** The thread's first message, a top-level message of the channel. */
  messageId: string;
  /**
   * The row's revision. A card doesn't follow its channel live, so a change
   * here, the row having news, is when the thread reads again.
   */
  revision: string;
};

export type FeedEmailThreadProps = {
  threadId: string;
  /**
   * Whether the card's row is shown. Until it is, the thread is only on
   * screen: nothing may be marked read.
   */
  shown: boolean;
};

/** The document a row's comments are on, as the row names it. */
export type FeedCommentDocument = {
  id: string;
  fileType?: string;
  /** What a Markdown document also is: a task, a snippet or a skill. */
  subType?: { type: string } | null;
};

export type FeedCommentThreadProps = {
  document: FeedCommentDocument;
  /** The thread's first comment. */
  threadId: string;
  /** As for a channel's message: the thread reads again when it changes. */
  revision: string;
  /** As for an email's thread: nothing is read before the row is shown. */
  shown: boolean;
};

/**
 * What the feed of cards takes from the app. The host passes
 * one only while the feed's rollout is on. None of its components may mark
 * anything read, or show the reader as having its channel or document open,
 * by mounting or by being in view.
 */
export type NotificationsFeedHost = {
  /** The channel input, bound to a conversation or to one thread of it. */
  ReplyComposer: Component<FeedReplyComposerProps>;
  /**
   * One message of a channel as the channel shows it, with its reactions, its
   * replies, its actions and its thread's own reply input.
   */
  MessageThread: Component<FeedMessageThreadProps>;
  /**
   * An email thread as the app's thread view shows it, without its subject:
   * its messages, their reply actions and the reply composer.
   */
  EmailThread: Component<FeedEmailThreadProps>;
  /** One comment thread of a document, with its reply input open. */
  CommentThread: Component<FeedCommentThreadProps>;
  /**
   * The app's mute menu for what a row is about; undefined when it can't be
   * muted. Read reactively: it follows what is muted now.
   */
  muteMenu: (entity: EntityData) => NotificationMuteMenuProps | undefined;
  /** Copy the link to what a row is about; false when nothing was copied. */
  copyLink: (entity: EntityData) => Promise<boolean>;
  /**
   * The app's Mark Unread for what a row is about; undefined when it has
   * none to offer, as for everything but a read email. Read reactively.
   */
  markUnread: (entity: EntityData) => (() => void) | undefined;
};
