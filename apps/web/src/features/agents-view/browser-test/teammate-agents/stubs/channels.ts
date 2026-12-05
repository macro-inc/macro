// The viewer's channel directory, from memory: a DM with Bo, whose last
// message is Bo's and unseen, and one with Ada.
import { agentId, ago, ME } from './data';

export * from '../../../../../lib/core/context/channels';

function dm(id: string, agent: string, message: string, at: string) {
  return {
    id,
    name: agent,
    channelType: 'direct_message' as const,
    isParticipant: true,
    viewedAt: ago(30),
    participants: [
      { userId: ME, leftAt: null },
      { userId: agentId(agent), leftAt: null },
    ],
    botParticipants: [],
    latestMessage: {
      messageId: `${id}-latest`,
      threadId: null,
      senderId: agentId(agent),
      content: message,
      createdAt: at,
      updatedAt: at,
      deletedAt: null,
      mentions: [],
    },
  };
}

const CHANNELS = [
  dm('dm-bo', 'Bo', 'Closed **three** support tickets', ago(5)),
  dm('dm-ada', 'Ada', 'Sent the November close', ago(120)),
];

export function useChannelDirectory() {
  return {
    channels: () => CHANNELS,
    complete: () => true,
  };
}
