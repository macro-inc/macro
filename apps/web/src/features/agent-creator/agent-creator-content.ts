import { agentDmRouteId } from '@app/features/agents-view/core/route';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import { openAgentDraftId } from './primitives/agent-drafts';

/**
 * Split content that opens the agent creator: a conversation with the agent
 * being invited, under its temporary channel id, in the Agents view beside
 * its teammates. Where the pane has no room for both, it opens as the
 * conversation itself.
 */
export function agentCreatorContent(): SplitContent {
  return { type: 'component', id: agentDmRouteId(openAgentDraftId()) };
}
