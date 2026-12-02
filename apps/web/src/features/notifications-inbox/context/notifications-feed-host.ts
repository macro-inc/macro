import type { EntityData } from '@entity';
import type { NotificationMuteMenuProps } from '@notifications/components/NotificationMuteMenu';
import type { Component } from 'solid-js';

/** A reply sent from a card, which then shows it under the row's messages. */
export type FeedSentReply = { id: string; text: string };

export type FeedReplyComposerProps = {
  channelId: string;
  /** The thread a reply joins; without one it is a message in the channel. */
  threadId?: string;
  placeholder: string;
  /** The mounted composer, so opening its row can put the keyboard in it. */
  onReady: (composer: { focus: () => void }) => void;
  /** A reply the server accepted. */
  onSent: (reply: FeedSentReply) => void;
  /** Esc with nothing left to close in the composer. */
  onEscape: () => void;
};

/**
 * What the feed of cards beside the list takes from the app. The host passes
 * one only while the feed's rollout is on.
 */
export type NotificationsFeedHost = {
  /** The channel input, bound to a conversation or to one thread of it. */
  ReplyComposer: Component<FeedReplyComposerProps>;
  /**
   * The app's mute menu for what a row is about; undefined when it can't be
   * muted. Read reactively: it follows what is muted now.
   */
  muteMenu: (entity: EntityData) => NotificationMuteMenuProps | undefined;
};
