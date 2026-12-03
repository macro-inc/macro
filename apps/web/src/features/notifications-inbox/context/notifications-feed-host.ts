import type { EntityData } from '@entity';
import type { NotificationMuteMenuProps } from '@notifications/components/NotificationMuteMenu';
import type { Component, JSX } from 'solid-js';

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
  /**
   * Whether the thread mounts with every reply showing: the row is about a
   * reply inside it, which a thread's folded replies could hide.
   */
  expanded: boolean;
  /**
   * What the row's notifications say about this message, shown until the
   * message arrives and in its place when it can't be shown: deleted, out of
   * the reader's reach, or its read failed.
   */
  fallback: JSX.Element;
};

export type FeedEmailThreadProps = {
  threadId: string;
  /**
   * Whether the reader has opened the card's row, or worked in the card,
   * since the card mounted. Until then the thread is only on screen: nothing
   * may be marked read, and nothing may tell a sender their mail was opened
   * (no read-receipt pixel, no remote image). It never turns false again
   * while the card is mounted.
   */
  opened: boolean;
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
  /** As for an email's thread: nothing is read before the card is opened. */
  opened: boolean;
};

export type FeedPullRequestProps = {
  /** The PR's foreign entity. */
  foreignEntityId: string;
  /** Whether the card shows the whole PR, not only its status and size. */
  expanded: boolean;
};

export type FeedAgentSessionProps = {
  sessionId: string;
  /** The row's revision: a session not yet opened reads again when it changes. */
  revision: string;
  /**
   * As for an email's thread: until then the session isn't followed live,
   * which would list the reader among its viewers.
   */
  opened: boolean;
};

export type FeedDocumentProps = {
  document: FeedCommentDocument;
  /** The row's revision: the picture reads the body again when it changes. */
  revision: string;
  /**
   * Whether the card's row is shown: the document's editor in place of its
   * picture. Only the shown row's card is live.
   */
  live: boolean;
};

/**
 * What the feed of cards takes from the app. The host passes
 * one only while the feed's rollout is on. None of its components may mark
 * anything read, or show the reader as having its channel, document or
 * session open, by mounting or by being in view; only `Document` once `live`,
 * which is its row being shown.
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
  /** A pull request's status and size, and once expanded the whole PR. */
  PullRequest: Component<FeedPullRequestProps>;
  /** An agent session's transcript with its composer. */
  AgentSession: Component<FeedAgentSessionProps>;
  /** A Markdown document or task: a picture of it, or its editor once shown. */
  Document: Component<FeedDocumentProps>;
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
