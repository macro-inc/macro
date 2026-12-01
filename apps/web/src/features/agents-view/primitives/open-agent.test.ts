import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AgentConversationEntity } from '../core/recent-conversations';
import type { RosterAgent } from '../core/roster';

const state = vi.hoisted(() => ({ dms: false, openDm: vi.fn() }));
vi.mock('@core/constant/featureFlags', () => ({
  get ENABLE_AGENT_DMS() {
    return state.dms;
  },
}));
vi.mock('@app/features/agent-dms/open-agent-dm', () => ({
  useOpenAgentDm: () => ({ open: state.openDm, pending: () => false }),
}));

import { createOpenAgent } from './open-agent';

const AGENT: RosterAgent = {
  id: 'scout',
  botId: 'scout',
  kind: 'agent',
  name: 'Scout',
  handle: 'scout',
  harness: 'in-memory',
  share: 'private',
  runtime: { label: 'Macro', connected: true },
};
const LATEST: AgentConversationEntity = {
  type: 'agent_session',
  id: 'session-1',
  name: 'Latest',
  ownerId: 'me',
  botId: 'scout',
  status: 'acp_ready',
};

describe('createOpenAgent', () => {
  const openConversation = vi.fn();
  const startConversationWith = vi.fn();
  const event = new MouseEvent('click');

  beforeEach(() => {
    state.dms = false;
    state.openDm.mockReset();
    state.openDm.mockResolvedValue(undefined);
    openConversation.mockReset();
    startConversationWith.mockReset();
  });

  it('opens the newest conversation when the agent has one', () => {
    state.dms = true;
    const open = createOpenAgent({ openConversation, startConversationWith });

    open(AGENT, LATEST, event);

    expect(openConversation).toHaveBeenCalledWith(LATEST, event);
    expect(state.openDm).not.toHaveBeenCalled();
    expect(startConversationWith).not.toHaveBeenCalled();
  });

  it('opens the direct conversation of an agent with no conversations', () => {
    state.dms = true;
    const open = createOpenAgent({ openConversation, startConversationWith });

    open(AGENT, undefined, event);

    expect(state.openDm).toHaveBeenCalledWith('scout');
    expect(startConversationWith).not.toHaveBeenCalled();
  });

  it('starts a new conversation with the agent where direct ones are off', () => {
    const open = createOpenAgent({ openConversation, startConversationWith });

    open(AGENT, undefined, event);

    expect(startConversationWith).toHaveBeenCalledWith(AGENT);
    expect(state.openDm).not.toHaveBeenCalled();
  });
});
