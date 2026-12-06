import { describe, expect, it } from 'vitest';
import {
  type AgentsRoute,
  agentDmRouteId,
  agentsRouteFromSegments,
  agentsRouteId,
  agentsRouteSegments,
  isAgentsWorkspaceRoute,
  parseAgentDmRoute,
  parseAgentsRoute,
} from './route';

describe('Agents workspace routes', () => {
  it.each<[AgentsRoute, string]>([
    [
      {
        mode: 'chat',
        conversation: { type: 'agent_session', id: 'session-1' },
      },
      'agents',
    ],
    [
      {
        mode: 'code',
        conversation: { type: 'agent_session', id: 'session-2' },
      },
      'coders',
    ],
    [
      { mode: 'chat', conversation: { type: 'chat', id: 'chat-1' } },
      'agent-chats',
    ],
  ])('round trips the selected conversation and mode: %j', (route, section) => {
    const id = agentsRouteId(route);
    expect(parseAgentsRoute(id)).toEqual(route);
    expect(agentsRouteSegments(id)).toEqual([section, route.conversation.id]);
    expect(agentsRouteFromSegments(section, route.conversation.id)).toBe(id);
  });

  it('does not claim unrelated routes or malformed component identities', () => {
    expect(agentsRouteFromSegments('md', 'document-1')).toBeUndefined();
    expect(parseAgentsRoute('agents')).toBeUndefined();
    expect(parseAgentsRoute('agents-session~agents~')).toBeUndefined();
    expect(parseAgentsRoute('agents-session~agents~id~extra')).toBeUndefined();
  });

  it('round trips an agent direct message shown beside the sidebar', () => {
    const id = agentDmRouteId('channel-1');

    expect(id).toBe('agents-session~agent-dms~channel-1');
    expect(parseAgentDmRoute(id)).toEqual({ channelId: 'channel-1' });
    expect(agentsRouteSegments(id)).toEqual(['agent-dms', 'channel-1']);
    expect(agentsRouteFromSegments('agent-dms', 'channel-1')).toBe(id);
    expect(isAgentsWorkspaceRoute(id)).toBe(true);
    // A DM is a channel, never one of the workspace's own conversations.
    expect(parseAgentsRoute(id)).toBeUndefined();
  });

  it('does not read a conversation or a malformed id as a direct message', () => {
    expect(
      parseAgentDmRoute('agents-session~agents~session-1')
    ).toBeUndefined();
    expect(parseAgentDmRoute('agents-session~agent-dms~')).toBeUndefined();
    expect(parseAgentDmRoute('agents-session~agent-dms~a~b')).toBeUndefined();
    expect(isAgentsWorkspaceRoute('agents')).toBe(false);
  });
});
