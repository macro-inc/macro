// The DM header's channel list, without the channels query.
import { type Accessor, createMemo } from 'solid-js';
import { AGENT_NAME, CHANNEL_ID } from './dm';

export * from '../../../../lib/core/context/channels';

// The fields of a directory channel the header reads.
const DM = {
  id: CHANNEL_ID,
  name: AGENT_NAME,
  channelType: 'direct_message',
  participants: [],
  botParticipants: [],
  agentDm: null,
} as const;

// As the real hooks, each takes the id or an accessor for it.
type ChannelId = string | Accessor<string>;

const channel = (channelId: ChannelId) =>
  (typeof channelId === 'function' ? channelId() : channelId) === CHANNEL_ID
    ? DM
    : undefined;

export function useChannel(channelId: ChannelId) {
  return createMemo(() => channel(channelId));
}

export function useChannelCanCall(channelId: ChannelId) {
  return () => channel(channelId) !== undefined;
}

export function useChannelName(channelId: ChannelId, fallback?: string) {
  return () => channel(channelId)?.name ?? fallback;
}

export function useChannelType(channelId: ChannelId) {
  return () => channel(channelId)?.channelType;
}
