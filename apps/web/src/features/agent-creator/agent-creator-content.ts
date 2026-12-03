import type { SplitContent } from '@components/app/split-layout/layoutManager';
import { openAgentDraftId } from './primitives/agent-drafts';

/**
 * Split content that opens the agent creator: a conversation with the agent
 * being invited, under its temporary channel id.
 */
export function agentCreatorContent(): SplitContent {
  return { type: 'channel', id: openAgentDraftId() };
}
