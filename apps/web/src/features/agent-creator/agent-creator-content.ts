import type { SplitContent } from '@components/app/split-layout/layoutManager';

/** The agent creator's split content id. */
export const AGENT_CREATOR_ID = 'agent-creator';

/** Split content that opens the agent creator for the viewer's team. */
export const AGENT_CREATOR_CONTENT: SplitContent = {
  type: 'component',
  id: AGENT_CREATOR_ID,
};
