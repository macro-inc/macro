import type { ChannelEntity } from '@app/features/entity/types/entity';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableAgentTeammates } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isAgentAccount, isDeactivatedAccount, tryMacroId } from '@core/user';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { useTeamAgentsQuery } from '@queries/team-agents/team-agents';
import { createMemo } from 'solid-js';
import type { ChannelsDataSource, ChannelsSources } from '../queries';

/**
 * Whether Chat lists a conversation. A DM with one of the team's agent
 * teammates lives in the Agents view instead, and one with a removed
 * teammate (its account deactivated) is listed nowhere.
 */
export function useListedInChat(): (channel: ChannelEntity) => boolean {
  const flag = useFeatureFlag(enableAgentTeammates);
  const enabled = () => !flag().loading && flag().enabled;
  const team = useCurrentTeamQuery(enabled);
  const teamId = () => (team.isSuccess ? (team.data?.team.id ?? '') : '');
  const agents = useTeamAgentsQuery(teamId, enabled);
  const viewerId = useUserId();
  const teammates = createMemo(
    () =>
      new Set(
        enabled() && agents.isSuccess
          ? agents.data.agents.map((agent) => agent.userId)
          : []
      )
  );

  const elsewhere = (userId: string) => {
    if (teammates().has(userId)) return true;
    const id = tryMacroId(userId);
    return isAgentAccount(id) && isDeactivatedAccount(id);
  };

  return (channel) => {
    if (channel.channelType !== 'direct_message') return true;
    const viewer = viewerId();
    return !(channel.participantIds ?? []).some(
      (userId) => userId !== viewer && elsewhere(userId)
    );
  };
}

function listedOnly(
  source: ChannelsDataSource,
  listed: (channel: ChannelEntity) => boolean
): ChannelsDataSource {
  const items = createMemo(() => source.items().filter(listed));
  return { ...source, items };
}

/** Chat's lists of conversations, without those it doesn't list. */
export function chatListSources(
  sources: ChannelsSources,
  listed: (channel: ChannelEntity) => boolean
): ChannelsSources {
  return {
    ...sources,
    direct_messages: listedOnly(sources.direct_messages, listed),
    recents: listedOnly(sources.recents, listed),
  };
}
