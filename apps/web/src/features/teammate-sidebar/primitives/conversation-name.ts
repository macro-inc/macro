import { useChannelName } from '@core/context/channels';
import type { Accessor } from 'solid-js';
import { useTeammateSidebar } from '../context/teammate-sidebar';

/**
 * A conversation's name as its header and composer show it. A DM with an
 * agent teammate reads the teammate's name from the team's agents, which a
 * rename updates at once, as its row and sidebar do; any other conversation
 * reads the channel directory's.
 */
export function useConversationName(
  channelId: string,
  fallback?: string
): Accessor<string | undefined> {
  const sidebar = useTeammateSidebar();
  const channelName = useChannelName(channelId, fallback);
  return () => sidebar?.teammate()?.name ?? channelName();
}
