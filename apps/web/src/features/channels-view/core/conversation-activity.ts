import type { ChannelEntity } from '@entity';

const DAY_MS = 24 * 60 * 60 * 1000;

/** A direct message stays listed this long after its latest message. */
export const RECENT_DIRECT_MESSAGE_DAYS = 7;

/** A channel stays listed this long after its latest message, as Slack's default. */
export const RECENT_CHANNEL_DAYS = 30;

/** What decides whether a conversation is worth a row in a focused section. */
export type ConversationActivity = {
  /** Milliseconds since the epoch, read once per build so rows agree. */
  now: number;
  /** The open conversation always keeps its row. */
  selectedChannelId?: string;
  /** Channels with an unread message or an unread mention of the viewer. */
  unreadChannelIds: ReadonlySet<string>;
  /** The channel has an unread mention of the viewer. */
  isMentioned: (channelId: string) => boolean;
  /** The viewer muted the channel itself (not a whole section). */
  isMuted: (channelId: string) => boolean;
};

function latestActivityMs(channel: ChannelEntity): number | undefined {
  const times = [channel.updatedAt, channel.latestMessage?.createdAt]
    .flatMap((value) => (value ? [new Date(value).getTime()] : []))
    .filter((time) => Number.isFinite(time));

  return times.length > 0 ? Math.max(...times) : undefined;
}

/** Whether the conversation had a message within its recency window. */
export function isRecentConversation(
  channel: ChannelEntity,
  now: number
): boolean {
  const latest = latestActivityMs(channel);
  if (latest === undefined) return false;

  const days =
    channel.channelType === 'direct_message'
      ? RECENT_DIRECT_MESSAGE_DAYS
      : RECENT_CHANNEL_DAYS;

  return now - latest <= days * DAY_MS;
}

/**
 * Whether a focused section lists the conversation, as Slack's sidebar does:
 * the open conversation and mentions always; a muted conversation otherwise
 * never; anything else while it is unread or had a message recently. Search
 * and Cmd+K still find every conversation.
 */
export function showsInFocusedSection(
  channel: ChannelEntity,
  activity: ConversationActivity
): boolean {
  if (channel.id === activity.selectedChannelId) return true;
  if (activity.isMentioned(channel.id)) return true;
  if (activity.isMuted(channel.id)) return false;
  if (activity.unreadChannelIds.has(channel.id)) return true;

  return isRecentConversation(channel, activity.now);
}
