// The gateway's pushes, from the page: `pushGatewayMessage` hands a message to
// every listener the panes registered, and the real check decides whether
// it is about their teammate.
import { onCleanup } from 'solid-js';
import { isTeamAgentTasksChanged } from '../../../../lib/queries/team-agents/activity';

export * from '../../../../lib/queries/team-agents/activity';

type GatewayMessage = { type: string; data: unknown };

const listeners = new Set<(message: GatewayMessage) => void>();

Object.assign(window, {
  pushGatewayMessage: (message: GatewayMessage) => {
    for (const listener of listeners) listener(message);
  },
});

export function useTeamAgentTasksChanged(
  agentUserId: () => string,
  onChanged: () => void
) {
  const listener = (message: GatewayMessage) => {
    if (isTeamAgentTasksChanged(message, agentUserId())) onChanged();
  };
  listeners.add(listener);
  onCleanup(() => listeners.delete(listener));
}
