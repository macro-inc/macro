import { useOpenAgentDm } from '@app/features/agent-dms/open-agent-dm';
import { ENABLE_AGENT_DMS } from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import type { AgentConversationEntity } from '../core/recent-conversations';
import type { RosterAgent } from '../core/roster';

/**
 * Opening an agent from its sidebar row. It opens on its newest conversation;
 * one with none opens its direct conversation where those exist, else a new
 * conversation with the agent selected.
 */
export function createOpenAgent(options: {
  openConversation: (
    conversation: AgentConversationEntity,
    event: MouseEvent
  ) => void;
  startConversationWith: (agent: RosterAgent) => void;
}) {
  const agentDm = ENABLE_AGENT_DMS ? useOpenAgentDm() : undefined;

  return (
    agent: RosterAgent,
    latest: AgentConversationEntity | undefined,
    event: MouseEvent
  ) => {
    if (latest) {
      options.openConversation(latest, event);
      return;
    }

    if (agentDm && agent.botId) {
      fireAndForget(agentDm.open(agent.botId), 'agents-view');
      return;
    }

    options.startConversationWith(agent);
  };
}
