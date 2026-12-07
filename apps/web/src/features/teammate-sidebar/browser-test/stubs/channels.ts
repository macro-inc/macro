// The viewer's channel directory, from memory.
import { AGENT, EMPTY, ME } from './data';

export * from '../../../../lib/core/context/channels';

function channel(id: string, name: string) {
  return {
    id,
    name,
    channelType: 'public' as const,
    participants: [{ userId: ME }, { userId: AGENT }],
    botParticipants: [],
  };
}

const CHANNELS = EMPTY
  ? []
  : [channel('ops', 'ops'), channel('finance', 'finance')];

export function useChannelDirectory() {
  return {
    channels: () => CHANNELS,
    complete: () => true,
  };
}

/** The DM is not in the directory: its name is the fallback it is given. */
export function useChannelName(_channelId: string, fallback?: string) {
  return () => fallback;
}
